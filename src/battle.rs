//! IV battle controller. Command columns are per actor. Only the active
//! command owns its child grid, which persists across actions and actors.
use crate::game::{actions, ptr, string, Action, View};
use crate::pages::{byte, half, party, table, Hero};
use zakuro_core::memory::Memory;

#[derive(Debug, Clone, PartialEq)]
pub struct Battle {
    pub members: Vec<(usize, Hero)>,
    pub partner: Option<Partner>,
    pub auto: bool,
    pub actor: usize,
    pub mode: u32,
    pub row: usize,
    pub commands: Vec<String>,
    pub list: Vec<Entry>,
    pub help: String,
    pub selected: usize,
    pub target: Option<usize>,
    pub enemies: Option<crate::targets::Targets>,
    pub order: [Option<u16>; 4],
    pub keys: Vec<Action>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    pub icon: Option<u16>,
    pub detail: String,
    pub id: Option<u32>,
}
impl Entry {
    fn basic(name: &str, icon: u16) -> Self {
        Self {
            name: name.into(),
            icon: Some(icon),
            detail: "0 MP".into(),
            id: None,
        }
    }
}
fn commands(actor: u32, count: u32) -> &'static [&'static str] {
    match (actor, count) {
        (0, 4) => &["Skill", "Item", "Flee", "Next"],
        (0, 6) => &["Skill", "Item", "Talk", "Swap", "Flee", "Next"],
        (1..=3, 3) => &["Skill", "Flee", "Next"],
        (1..=3, 4) => &["Skill", "Swap", "Flee", "Next"],
        _ => &[],
    }
}
fn skills(m: &Memory, q: u32, actor: u32, target: bool) -> Option<(Vec<Entry>, usize)> {
    let count = m.plain_read32(q + 0x1f4)? as usize;
    let row = m.plain_read32(q + 0x1f8)? as usize;
    if row >= count || count > 10 {
        return None;
    }
    let mut ids = Vec::new();
    for i in 0..8 {
        let id = half(m, q + 0x3dc + 16 * actor + 2 * i)? as u32;
        if id == 0 || id == 65535 {
            break;
        }
        ids.push(id);
    }
    let mut labels = vec![Entry::basic("Attack", 7)];
    match count.checked_sub(ids.len())? {
        1 => {}
        2 if actor == 0 => labels.push(Entry::basic("Shoot", 8)),
        _ => return None,
    }
    for id in ids {
        let (name, mut cost) = skill(m, id)?;
        // Pending MP can still refer to the previous row during navigation.
        if target && row == labels.len() {
            let delta = m.plain_read32(q + 0x430 + 4 * actor)? as i32;
            if (-9999..0).contains(&delta) {
                cost = delta.unsigned_abs()
            }
        }
        let flags = skill_flags(m, id)?;
        labels.push(Entry {
            name,
            icon: Some((flags & 31) as u16),
            detail: format!("{cost} MP"),
            id: Some(id),
        });
    }
    Some((labels, row))
}
// The guest fights independently. Never include this slot in party navigation.
#[derive(Debug, Clone, PartialEq)]
pub struct Partner {
    pub id: u16,
    pub name: String,
    pub hp: u16,
    pub max_hp: u16,
}
impl Partner {
    fn read(m: &Memory) -> Option<Self> {
        let s = ptr(m, 0x43e2ac)?;
        let guest = s + 0x9198;
        // 1201 is shared by the Samurai. The NPC ID follows their entire record.
        let id = half(m, s + 0x979c)?;
        if half(m, guest + 0x46)? != 1201 || !(3..=5).contains(&id) {
            return None;
        }
        let index = u32::from(id - 2);
        let max_hp = half(m, guest + 0x1c)?;
        let hp = half(m, guest + 0x2a)?;
        let (names, count) = table(m, 25, 0, 44)?;
        if max_hp == 0 || hp > max_hp || index >= count {
            return None;
        }
        let record = names + 44 * index;
        if half(m, record + 32)? != id {
            return None;
        }
        let name = string(m, record, 32)?;
        (!name.is_empty()).then_some(Self {
            id,
            name,
            hp,
            max_hp,
        })
    }
}

fn items(m: &Memory, q: u32, help: &mut String) -> Option<(Vec<Entry>, usize)> {
    let start = m.plain_read32(q + 0x2c4)?;
    let count = m.plain_read32(q + 0x2bc)?;
    let row = m.plain_read32(q + 0x2c0)?;
    if count > 124 || start >= count {
        return None;
    }
    let visible = m.plain_read32(q + 0x2b8)?.min(count - start).min(10);
    if row >= visible {
        return None;
    }
    let s = ptr(m, 0x43e2ac)?;
    let (base, n) = table(m, 8, 1, 128)?;
    let mut rows = Vec::new();
    let mut selected = None;
    for i in start..start + visible {
        let id = half(m, q + 0x440 + 2 * i)? as u32;
        if id == 0 || id > n {
            return None;
        }
        let record = base + (id - 1) * 128;
        if u32::from(half(m, record + 96)?) != id {
            return None;
        }
        if i == start + row {
            selected = Some((id, record));
        }
        let name = string(m, record, 32)?;
        let owned = half(m, s + 0x9962 + 2 * id)?;
        rows.push(Entry {
            name,
            icon: byte(m, record + 108).map(u16::from),
            detail: format!("×{owned}"),
            id: None,
        });
    }
    let (id, record) = selected?;
    *help = crate::camp::description(m, id, record).unwrap_or_default();
    Some((rows, row as usize))
}
fn turn_order(ranks: [u16; 4]) -> [Option<u16>; 4] {
    // Queue entries index party slots. Ignore transient duplicate ranks.
    ranks.map(|v| (v < 4 && ranks.iter().filter(|&&r| r == v).count() == 1).then_some(v))
}
// The active strip survives actor changes, attacks, and enemy turns. Other
// modes can also expose Back but leave Auto or Effects bound alongside it.
fn auto_battle(m: &Memory) -> bool {
    let Some(r) = ptr(m, 0x43da2c) else {
        return false;
    };
    matches!(byte(m, r + 0x10), Some(1 | 2))
        && byte(m, r + 0x4c4) == Some(1)
        && [0x510012, 0x510012, 0x510012, 0x510012, 0x20002, 0x510012]
            .into_iter()
            .enumerate()
            .all(|(i, value)| m.plain_read32(r + 0x494 + 4 * i as u32) == Some(value))
}

impl Battle {
    pub(crate) fn command_actor(&self) -> Option<usize> {
        // Next leaves the outgoing actor lit through phase 23. Its menu
        // already closed, so this phase must stay out of the input path.
        (!self.auto && self.actor < 4 && matches!(self.mode, 1 | 8 | 10 | 12 | 18 | 19 | 23 | 34))
            .then_some(self.actor)
    }

    pub fn tag(&self) -> (&'static str, usize) {
        if self.auto {
            return ("auto_battle", 0);
        }
        match self.mode {
            1 => ("battle", self.row),
            2 => ("battle_effects", 0),
            8 => ("skills", self.selected),
            10 => ("items", self.selected),
            12 => ("talk", self.selected),
            19 => ("target", self.selected),
            34 => ("ally", self.target.unwrap_or(0)),
            _ => ("combat", 0),
        }
    }
    pub fn read(m: &Memory) -> Option<View> {
        let q = ptr(m, 0x439ca8)? + 0x54a0;
        if ptr(m, q)? != ptr(m, 0x435d90)? {
            return None;
        }
        let mode = m.plain_read32(q + 8)?;
        // The dialogue strip persists between negotiations and partner
        // lines. Hide text is valid even during an OK-only handoff.
        if let Some(r) = ptr(m, 0x43da2c) {
            if m.plain_read32(r + 0x498) == Some(0x003b0006) {
                if let Some(View::Actions(keys)) = crate::game::read_actions(m, true) {
                    return Some(View::Actions(keys));
                }
            }
        }
        Self::panel(m, q, mode).map(View::Battle)
    }

    fn panel(m: &Memory, q: u32, mode: u32) -> Option<Self> {
        let actor = m.plain_read32(q + 0x1c)?;
        let members = party(m)?;
        let order = turn_order(std::array::from_fn(|i| {
            half(m, q + 0x34 + i as u32 * 2).unwrap_or(u16::MAX)
        }));
        let enemies = crate::targets::Targets::read(
            mode,
            q,
            ptr(m, 0x435d90)?,
            |id| {
                table(m, 0, 0, 148).is_some_and(|(p, n)| {
                    u32::from(id) < n && byte(m, p + 148 * u32::from(id) + 2) == Some(0x37)
                })
            },
            |a| m.plain_read32(a),
        );
        let mut b = Self {
            auto: auto_battle(m),
            enemies,
            order,
            members,
            partner: Partner::read(m),
            help: String::new(),
            mode,
            actor: actor as usize,
            row: 0,
            commands: Vec::new(),
            list: Vec::new(),
            selected: 0,
            target: None,
            keys: Vec::new(),
        };
        if mode == 2 && !b.auto {
            if let Some(View::Actions(keys)) = crate::game::read_actions(m, true) {
                b.keys = keys;
            }
            return Some(b);
        }
        if b.auto || actor >= 4 || !matches!(mode, 1 | 8 | 10 | 12 | 18 | 19 | 34) {
            return Some(b);
        }
        let rail = q + actor * 0x64;
        let count = m.plain_read32(rail + 0x80)?;
        let row = m.plain_read32(rail + 0x90)? as usize;
        let commands = commands(actor, count);
        let Some(&command) = commands.get(row) else {
            return Some(b);
        };
        b.row = row;
        if let Some(View::Actions(keys)) = actions(m) {
            b.keys = keys
        }
        // Phase 18 is the twenty-tick lead-in. Keep the pending action but retire all list hits.
        let target = matches!(mode, 18 | 19 | 34);
        if mode == 18 {
            b.keys.clear();
        }
        if !target {
            b.commands = commands.iter().map(|s| s.to_string()).collect()
        }
        if mode == 34 {
            b.target = m
                .plain_read32(q + 0x3b0)
                .filter(|&x| x < 4)
                .map(|x| x as usize)
        }
        let grid = match (command, mode) {
            ("Skill", 8 | 18 | 19 | 34) => skills(m, q, actor, target),
            ("Item", 10 | 18 | 19 | 34) => items(m, q, &mut b.help),
            ("Talk", 12 | 18 | 19)
                if m.plain_read32(q + 0x320) == Some(1) && m.plain_read32(q + 0x324) == Some(0) =>
            {
                Some((
                    vec![Entry {
                        name: "Scout".into(),
                        icon: Some(14),
                        detail: String::new(),
                        id: None,
                    }],
                    0,
                ))
            }
            _ => None,
        };
        if let Some((labels, selected)) = grid {
            b.selected = selected;
            b.list = labels;
        }
        if let Some(item) = b.list.get(b.selected).filter(|_| b.help.is_empty()) {
            b.help = match item.id {
                Some(id) => skill_help(m, id).unwrap_or_default(),
                None if command == "Skill" => attack_help(m).unwrap_or_default(),
                None => String::new(),
            }
        }
        if b.help.is_empty() && matches!(mode, 1 | 12) {
            if let Some(root) = ptr(m, 0x43da2c) {
                b.help = [
                    string(m, root + 0x4d0, 64).unwrap_or_default(),
                    string(m, root + 0x510, 64).unwrap_or_default(),
                ]
                .join("\n");
            }
        }
        Some(b)
    }
}

/// IV's Smirk splash has a shorter lifetime than the condition on the
/// party record. The retired sprite retains its group and index.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Smirk {
    pub alpha: f32,
    scale: f32,
    center: [i16; 2],
}
impl Smirk {
    fn read(m: &Memory, p: u32) -> Option<Self> {
        if m.plain_read32(p + 4)? != 3002 {
            return None;
        }
        let alpha = f32::from_bits(m.plain_read32(p + 0x20)?);
        let scale = f32::from_bits(m.plain_read32(p + 0x24)?);
        if !(alpha > 0. && alpha <= 1. && scale > 0. && scale <= 4.) {
            return None;
        }
        let center = m.plain_read32(p + 0x18)?;
        Some(Self {
            alpha,
            scale,
            center: [center as i16, (center >> 16) as i16],
        })
    }
    pub fn bounds(self, x: i32) -> [i32; 4] {
        // Keep even the expanding word inside its own card.
        let half = (49. * self.scale).round().clamp(2., 64.) as i32;
        let cx = x + (64 + (self.center[0] as i32).rem_euclid(79) - 41).clamp(half, 128 - half);
        let cy = 108 + (self.center[1] as i32 - 106) * 3 / 4;
        [cx - half, cy - half / 2, half * 2, half]
    }
}
#[derive(Default, Clone, Copy, PartialEq)]
pub struct Effects {
    pub smirks: [Option<Smirk>; 4],
    pub damage: [crate::damage::Feedback; 8],
    pub labels: [Option<crate::damage::HitLabel>; 9],
}
#[derive(Default)]
pub struct FeedbackQueue {
    history: [Effects; 4],
    next: Effects,
    pub visible: Effects,
}
impl FeedbackQueue {
    // Sample even without a present. At 3920 the sprite is already half
    // opaque, while the lower display first shows that pose at 3924.
    pub fn sample(&mut self, view: &View, m: &Memory, tick: u64) {
        if !matches!(view, View::Battle(_)) {
            *self = Self::default();
            return;
        }
        if let Some(base) = ptr(m, 0x439ca8) {
            let now = Effects {
                smirks: std::array::from_fn(|i| Smirk::read(m, base + 0x3a60 + i as u32 * 0x8c)),
                damage: crate::damage::Feedback::read(base, |a| m.plain_read32(a)),
                labels: crate::damage::HitLabel::read(base, |a| m.plain_read32(a)),
            };
            self.next = std::mem::replace(&mut self.history[tick as usize % 4], now);
        }
    }
    pub fn latch(&mut self) -> bool {
        std::mem::replace(&mut self.visible, self.next) != self.next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actor_changes_the_four_command_strip() {
        assert_eq!(commands(0, 4)[1], "Item");
        assert_eq!(commands(1, 4)[1], "Swap");
        for actor in 1..=3 {
            assert_eq!(commands(actor, 3), ["Skill", "Flee", "Next"]);
        }
        assert!(commands(0, 3).is_empty());
        assert_eq!(commands(0, 6)[2], "Talk");
        assert!(commands(4, 4).is_empty());
    }
    #[test]
    fn order_follows_living_members_instead_of_party_indices() {
        assert_eq!(
            turn_order([65535, 2, 1, 0]),
            [None, Some(2), Some(1), Some(0)]
        );
        assert_eq!(turn_order([0; 4]), [None; 4]);
    }
}

pub(crate) fn skill(m: &Memory, id: u32) -> Option<(String, u32)> {
    // Passive skills occupy a second, shorter table. Its +34 field
    // describes the passive and is not an MP cost.
    let (section, stride, index) = match id {
        1..=400 => (0, 104, id - 1),
        401..=500 => (1, 60, id - 401),
        _ => return None,
    };
    let (base, n) = table(m, 4, section, stride)?;
    if index >= n {
        return None;
    }
    let at = base + index * stride;
    if half(m, at + 32)? as u32 != id {
        return None;
    }
    let addr = m.plain_read32(0x446548 + 4 * id)?;
    if !(0x100000..0x430000).contains(&addr) {
        return None;
    }
    Some((
        string(m, addr, 48)?,
        if section == 1 {
            0
        } else {
            byte(m, at + 34)? as u32
        },
    ))
}

// All three USA battle messages use the same four live MSG2 arguments.
// Sword (0x3171f8), gun plus ammunition (0x309b8c), or the active demon
// (0x29dcd4) supplies them. Slot 3 is also a skill's target, so never
// consult this outside the basic rows of the active Skill grid.
fn attack_help(m: &Memory) -> Option<String> {
    let arg = |i: u32| string(m, 0x4dfc08 + 96 * i, 32);
    attack_message(&arg(3)?, &arg(4)?, &arg(5)?, &arg(6)?)
}

fn attack_message(hits: &str, element: &str, target: &str, add: &str) -> Option<String> {
    let count = |s: &str| !s.is_empty() && s.bytes().all(|x| x.is_ascii_digit());
    if !hits
        .split_once('~')
        .map_or_else(|| count(hits), |(a, b)| count(a) && count(b))
        || [element, target, add].contains(&"")
    {
        return None;
    }
    Some(format!(
        "{hits} attack(s) with the {element} element\nTarget: {target} Add: {add}"
    ))
}

fn skill_info(m: &Memory, id: u32) -> Option<u32> {
    let (base, count) = table(m, 4, 0, 104)?;
    if !(1..=count).contains(&id) {
        return None;
    }
    m.plain_read32(base + (id - 1) * 104 + 40)
}

pub(crate) fn skill_flags(m: &Memory, id: u32) -> Option<u8> {
    Some(skill_info(m, id)? as u8)
}

pub(crate) fn skill_help(m: &Memory, id: u32) -> Option<String> {
    let (base, count) = table(m, 17, 1, 102)?;
    if !(1..=count).contains(&id) {
        return None;
    }
    let at = base + (id - 1) * 102;
    if half(m, at)? as u32 != id {
        return None;
    }
    let template = string(m, at + 2, 100)?;
    if !template.contains('<') {
        return (template != "Dummy").then_some(template);
    }
    expand_skill(&template, skill_info(m, id)?)
}

// USA 0x29cc80 uses bits 12..16 for the help element, independently
// of the icon in bits 0..4. The fourth target bit is set on skill 127.
fn expand_skill(template: &str, flags: u32) -> Option<String> {
    let target = [
        "1 enemy",
        "All enemies",
        "1 ally",
        "All allies",
        "Self",
        "Everyone",
        "Multi-enemies",
        "1 ally",
        "All allies",
    ]
    .get(((flags >> 5) & 15) as usize)?;
    let mut desc = template.replace("<help_prm 15>", target);
    if desc.contains("<help_prm 14>") {
        let element = match (flags >> 12) & 31 {
            0 => "Phys",
            1 => "Gun",
            2 => "Fire",
            3 => "Ice",
            4 => "Elec",
            5 => "Force",
            6 => "Light",
            7 => "Dark",
            17 => "Almighty",
            _ => return None,
        };
        desc = desc.replace("<help_prm 14>", element);
    }
    (!desc.contains('<') && desc != "Dummy").then_some(desc)
}

#[cfg(test)]
mod help_tests {
    use super::*;

    #[test]
    fn basic_attacks_require_their_own_hit_count() {
        assert_eq!(
            attack_message("1~3", "Phys", "1 enemy", "Sleep").as_deref(),
            Some("1~3 attack(s) with the Phys element\nTarget: 1 enemy Add: Sleep")
        );
        assert_eq!(
            attack_message("2", "Fire", "Multi-enemies", "None").as_deref(),
            Some("2 attack(s) with the Fire element\nTarget: Multi-enemies Add: None")
        );
        assert!(attack_message("1 ally", "Phys", "1 enemy", "Sleep").is_none());
        assert!(attack_message("", "Phys", "1 enemy", "Sleep").is_none());
    }

    #[test]
    fn skill_text_is_independent_of_icon_and_uses_the_full_target() {
        let t = "<help_prm 14> attack\nTarget: <help_prm 15>";
        assert_eq!(
            expand_skill(t, 0x23100c).as_deref(),
            Some("Almighty attack\nTarget: 1 enemy")
        );
        assert_eq!(
            expand_skill(t, 0x2224c0).as_deref(),
            Some("Fire attack\nTarget: Multi-enemies")
        );
        for (word, name) in [
            (0x2204ab, "Everyone"),
            (0x22050c, "All allies"),
            (0x22064a, "1 ally"),
        ] {
            assert_eq!(expand_skill("<help_prm 15>", word).as_deref(), Some(name));
        }
    }
}
