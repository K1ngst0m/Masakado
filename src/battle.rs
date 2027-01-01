//! IV battle controller. Command columns are per actor. Only the active
//! command owns its child grid, which persists across actions and actors.
use crate::game::{actions, ptr, string, Action, View};
use crate::pages::{byte, half, party, table, Hero};
use zakuro_core::memory::Memory;

// Group effects have no movable cursor. Q+3b0 retains the last single
// recipient while the guest lights only the cards that will benefit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AllyTarget {
    Single(usize),
    Group([u8; 4]),
}

impl AllyTarget {
    pub fn marked(self, slot: usize) -> bool {
        match self {
            Self::Single(i) => i == slot,
            Self::Group(flags) => flags.get(slot) == Some(&1),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(test, derive(Default))]
pub struct Battle {
    pub members: Vec<(usize, Hero)>,
    pub partner: Option<Partner>,
    pub partner_x: Option<u16>,
    pub auto: bool,
    pub actor: usize,
    pub mode: u32,
    pub row: usize,
    pub commands: Vec<String>,
    /// The commands while they are only there to be looked at: as the menu of a
    /// turn comes in, and while one of them opens its list or passes the turn on.
    pub waiting: Vec<String>,
    pub list: Vec<Entry>,
    pub first: usize,
    pub total: usize,
    pub dimmed: u16,
    pub help: String,
    pub selected: usize,
    pub target: Option<AllyTarget>,
    pub enemies: Option<crate::targets::Targets>,
    pub order: [Option<u16>; 4],
    pub keys: Vec<Action>,
    /// The keys on the lower screen, whether it takes them right now or not.
    pub strip: Vec<Action>,
    /// What the chosen move would do to the HP and MP of each member.
    pub changes: [[i32; 2]; 4],
}
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub rank: u8,
    pub name: String,
    pub icon: Option<u16>,
    pub detail: String,
    pub id: Option<u32>,
}
impl Entry {
    fn basic(name: &str, icon: u16) -> Self {
        Self {
            name: name.into(),
            rank: 0,
            icon: Some(icon),
            detail: "0 MP".into(),
            id: None,
        }
    }
}
// USA 0x292bb8 checks the complete skill list. The battle grid omits
// passives, including both kinds of Knowhow that grant Item.
fn item_knowhow(m: &Memory, s: u32, actor: u32) -> Option<bool> {
    let index = u32::from(byte(m, s + 0x9193 + actor)?);
    if index >= 24 {
        return None;
    }
    let d = s + 0x11c + 0x604 * index;
    for i in 0..8 {
        let id = u32::from(half(m, d + 0x34 + i * 2)?);
        if (401..=500).contains(&id) {
            let (base, n) = table(m, 4, 1, 60)?;
            let row = base + (id - 401) * 60;
            if id - 401 >= n || u32::from(half(m, row + 32)?) != id {
                return None;
            }
            if byte(m, row + 0x35)? != 0 {
                return Some(true);
            }
        }
    }
    Some(false)
}

fn command_labels(mask: u16, count: u32) -> Option<Vec<&'static str>> {
    if mask.count_ones() != count || !(2..=8).contains(&count) || mask & !0x1fe != 0 {
        return None;
    }
    let names = [
        "Skill", "DDS", "Item", "Talk", "Swap", "Flee", "Fusion", "Next",
    ];
    Some(
        names
            .into_iter()
            .enumerate()
            .filter_map(|(i, name)| (mask & (2 << i) != 0).then_some(name))
            .collect(),
    )
}

// USA 0x22a0c4. SubQuestData describes eight-byte rows, but the
// lookup advances by a pair and tests flags in the first half only.
fn escort_flags(m: &Memory, s: u32) -> Option<u16> {
    if half(m, s + 0x97a0)? & 1 == 0 {
        return None;
    }
    let id = half(m, s + 0x91de)?;
    let (base, halves) = table(m, 28, 2, 8)?;
    escort_record(id, halves, |offset| half(m, base + offset))
}

fn escort_record(id: u16, halves: u32, read: impl Fn(u32) -> Option<u16>) -> Option<u16> {
    if id == 0 || halves > 512 {
        return None;
    }
    let offset = (0..halves / 2)
        .map(|i| i * 16)
        .find(|&p| read(p) == Some(id))?;
    read(offset + 4)
}

// USA 0x297f40 tests BattleComTable IDs in ascending order. Different
// unlocks can have the same count. Recheck against the live rail.
fn commands(m: &Memory, q: u32, actor: u32, count: u32) -> Option<Vec<&'static str>> {
    let s = ptr(m, 0x43e2ac)?;
    let j = ptr(m, q)?;
    let (rows, n) = table(m, 22, u32::from(actor != 0), 96)?;
    if actor > 3 || n > 9 {
        return None;
    }
    let restricted = m.plain_read32(j + 0x44a0)? & 0x40000 != 0;
    let enabled = |base: u32, bit: u16| -> Option<bool> {
        Some(bit == 0 || byte(m, base + u32::from(bit / 8))? & (1 << (bit % 8)) != 0)
    };
    let mut mask = 0u16;
    for i in 0..n {
        let row = rows + 96 * i;
        let id = byte(m, row)?;
        if !(1..=8).contains(&id)
            || byte(m, row + 1)? != 1
            || !enabled(s + 0xb9a4, half(m, row + 0x5c)?)?
            || !enabled(s + 0x981e, half(m, row + 0x5e)?)?
            || (restricted && byte(m, row + 0x5b)? != 0)
        {
            continue;
        }
        match id {
            2 => {
                // USA 0x293c2c checks twelve DDS slots.
                let mut dds = m.plain_read32(j + 0x44a8)? & 64 != 0
                    || (1..=4).contains(&m.plain_read32(j + 0x2f34)?);
                for slot in 0..12 {
                    dds = dds || half(m, s + 0x2485c + 76 * slot)? != 0;
                }
                if restricted || !dds {
                    continue;
                }
            }
            3 if actor != 0 && !item_knowhow(m, s, actor)? => continue,
            5 if actor != 0 && byte(m, q + 0x891)? != 0 => continue,
            _ => {}
        }
        mask |= 1 << id;
    }
    // USA 0x23de14 can leave only Flee and Next for Flynn.
    if actor == 0 && count == 2 && escort_flags(m, s)? & 1 != 0 {
        mask &= (1 << 6) | (1 << 8);
    }
    command_labels(mask, count)
}
// Flynn’s permanent table includes passives. Active lists are filtered and
// sorted independently, so match by skill ID, never by displayed row.
pub(crate) fn hero_rank(m: &Memory, s: u32, id: u32) -> u8 {
    (0..8)
        .find(|i| half(m, s + 0xc4 + 2 * i).map(u32::from) == Some(id))
        .and_then(|i| byte(m, s + 0xd4 + i))
        .unwrap_or(0)
        .saturating_sub(1)
}

// USA 0x29ac70 and 0x28412c. Flynn's displayed rank already excludes
// the initial learning event. Only type 4 steps reduce MP, and a zero
// type ends the sequence even if another slot contains stale data.
fn rank_cost(
    base: u32,
    rank: u8,
    flags: u32,
    mut step: impl FnMut(u32) -> Option<u16>,
) -> Option<u32> {
    if base == 0 || rank == 0 || flags & (1 << 31) != 0 {
        return Some(base);
    }
    let mut cost = base;
    for i in 0..u32::from(rank.min(8)) {
        let [kind, amount] = step(i)?.to_le_bytes();
        match kind {
            0 => break,
            4 => cost = cost.saturating_sub(u32::from(amount)),
            _ => {}
        }
    }
    Some(cost.max(1))
}

pub(crate) fn script_mp(id: u32, base: u32) -> u32 {
    crate::packages::logic::cost(id as u16, base as i32) as u32
}
pub(crate) fn ranked_mp(m: &Memory, id: u32, base: u32, rank: u8) -> Option<u32> {
    normal_mp(m, id, base, rank).map(|v| script_mp(id, v))
}
fn normal_mp(m: &Memory, id: u32, base: u32, rank: u8) -> Option<u32> {
    if rank == 0 || base == 0 || id > 400 {
        return Some(base);
    }
    let record = active_skill_record(m, id)?;
    rank_cost(base, rank, m.plain_read32(record + 56)?, |i| {
        half(m, record + 88 + 2 * i)
    })
}

#[test]
fn whisper_reductions_follow_the_skill_steps_and_stop_at_the_terminator() {
    let dia = [0x502, 0x104, 0x502, 0x502, 0x502, 0x502, 0x502, 0x502];
    for (rank, mp) in [(0, 5), (1, 5), (2, 4), (3, 4), (8, 4)] {
        assert_eq!(rank_cost(5, rank, 0, |i| Some(dia[i as usize])), Some(mp));
    }
    let short = [0x204, 0, 0x104];
    assert_eq!(
        rank_cost(5, 3, 0, |i| short.get(i as usize).copied()),
        Some(3)
    );
    assert_eq!(rank_cost(2, 1, 0, |_| Some(0x204)), Some(1));
    assert_eq!(rank_cost(5, 3, 1 << 31, |_| None), Some(5));
    assert_eq!(rank_cost(0, 3, 0, |_| None), Some(0));
}

// Skill Smoother belongs to demons, even when they share a spell with
// Flynn. Resolve the purchased App records once per list (USA 0x29abc0).
#[derive(Clone, Copy, Default)]
pub(crate) struct DemonCost(u32);
impl DemonCost {
    pub fn read(m: &Memory, state: u32) -> Option<Self> {
        let mut owned = byte(m, state + 0x981f)? >> 4;
        if owned == 0 {
            return Some(Self::default());
        }
        let (base, count) = table(m, 11, 0, 64)?;
        let mut reduction = 0u32;
        for i in 0..count.min(141) {
            let at = base + 64 * i;
            let id = half(m, at + 32)?;
            if (12..=15).contains(&id) && owned & (1 << (id - 12)) != 0 {
                reduction = reduction.checked_add(m.plain_read32(at + 56)?)?;
                owned &= !(1 << (id - 12));
                if owned == 0 {
                    return Some(Self(reduction));
                }
            }
        }
        None
    }
    // A mixed grid can have the same move twice at different ranks and costs.
    pub fn rank_and_cost(
        self,
        m: &Memory,
        hero: Option<u32>,
        id: u32,
        base: u32,
    ) -> Option<(u8, u32)> {
        if let Some(state) = hero {
            let rank = hero_rank(m, state, id);
            Some((rank, ranked_mp(m, id, base, rank)?))
        } else {
            Some((0, script_mp(id, self.apply(base))))
        }
    }
    pub fn apply(self, base: u32) -> u32 {
        if base == 0 {
            0
        } else {
            base.saturating_sub(self.0).max(1)
        }
    }
}
#[test]
fn smoother_applies_to_active_skills_without_pricing_passives() {
    for (base, expected) in [(0, 0), (1, 1), (4, 1), (5, 1), (12, 8)] {
        assert_eq!(DemonCost(4).apply(base), expected);
    }
    assert_eq!(DemonCost(1).apply(5), 4);
    assert_eq!(DemonCost::default().apply(5), 5);
}

// Slot numbers can have holes after a knockout. MP belongs to the
// acting slot, not the matching index in the compact member list.
// SkillData +40 publishes separate field (bit 9) and battle (bit 10)
// permissions. Field-only skills stay in the scrollable combat list.
fn unavailable_skill(flags: u32, mp: Option<u16>, cost: u32, row: usize) -> u16 {
    if flags & 0x400 == 0 || mp.is_some_and(|value| u32::from(value) < cost) {
        1 << row
    } else {
        0
    }
}

// After Shoot unlocks, even Flynn's first five spells can overflow
// the six-row grid. The guest retains its scroll position on the way
// back up and while choosing a target.
fn skill_window(count: usize, start: usize, row: usize) -> Option<std::ops::Range<usize>> {
    if count > 10 || start >= count || row >= (count - start).min(6) {
        return None;
    }
    Some(start..(start + 6).min(count))
}

// The stock picker retains the caster’s skill row. Its index includes
// Attack and, for a gun-equipped Flynn, Shoot.
fn skill_ids(m: &Memory, q: u32, actor: u32, count: usize) -> Option<(Vec<u32>, usize)> {
    if actor >= 4 {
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
    let basic = count.checked_sub(ids.len())?;
    (basic == 1 || (actor == 0 && basic == 2)).then_some((ids, basic))
}

fn skills(m: &Memory, q: u32, battle: &mut Battle, target: bool) -> Option<(Vec<Entry>, usize)> {
    let actor = battle.actor as u32;
    let state = ptr(m, 0x43e2ac)?;
    let hero = (actor == 0).then_some(state);
    let demon = if actor == 0 {
        DemonCost::default()
    } else {
        DemonCost::read(m, state)?
    };
    let mp = battle
        .members
        .iter()
        .find(|(slot, _)| *slot == battle.actor)
        .map(|(_, h)| h.mp);
    let mut dimmed = 0;
    let count = m.plain_read32(q + 0x1f4)? as usize;
    let row = m.plain_read32(q + 0x1f8)? as usize;
    let window = skill_window(count, m.plain_read32(q + 0x1fc)? as usize, row)?;
    let (ids, basic) = skill_ids(m, q, actor, count)?;
    let mut labels = vec![Entry::basic("Attack", 7)];
    if basic == 2 {
        labels.push(Entry::basic("Shoot", 8));
    }
    let mut patients = None;
    for id in ids {
        let (name, base) = skill(m, id)?;
        let (rank, mut cost) = demon.rank_and_cost(m, hero, id, base)?;
        // Pending MP can still refer to the previous row during navigation.
        if target && window.start + row == labels.len() {
            let delta = m.plain_read32(q + 0x430 + 4 * actor)? as i32;
            if (-9999..0).contains(&delta) {
                cost = delta.unsigned_abs()
            }
        }
        let record = active_skill_record(m, id)?;
        let flags = m.plain_read32(record + 40)?;
        dimmed |= unavailable_skill(flags, mp, cost, labels.len());
        // Dia and its group variants can be inspected even when every
        // living ally is at full HP. The reserve and partner do not count.
        if flags & 31 == 10 && matches!((flags >> 5) & 15, 2 | 3) {
            let party = patients.get_or_insert_with(|| recipients(m, q));
            if let (Some(units), Some(amount), Some(effect)) =
                (party.as_ref(), half(m, record + 54), byte(m, record + 56))
            {
                if healing_target(units, amount != 0, effect) == Some(false) {
                    dimmed |= 1 << labels.len();
                }
            }
        }
        labels.push(Entry {
            rank,
            name,
            icon: Some((flags & 31) as u16),
            detail: format!("{cost} MP"),
            id: Some(id),
        });
    }
    battle.first = window.start;
    battle.total = count;
    battle.dimmed = dimmed >> window.start;
    labels.truncate(window.end);
    labels.drain(..window.start);
    Some((labels, row))
}
// NPC table keys in GuestParamData section order. The last two sections
// are in reverse NPC order and have one level record apiece.
pub(crate) const GUEST_IDS: [u16; 5] = [3, 4, 5, 93, 92];

// The guest fights independently. Never include this slot in party navigation.
#[derive(Debug, Clone, PartialEq)]
pub struct Partner {
    pub id: u16,
    pub escort: bool,
    pub name: String,
    pub hp: u16,
    pub max_hp: u16,
}
// The partner slides over the lower screen for a manual assist only.
// Use the battle task's own tick so resuming in the middle of an assist
// never replays its entrance. Auto skips the cut-in and goes to mode 32.
fn partner_x(mode: u32, actor: u32, tick: u32) -> Option<u16> {
    if mode != 31 || actor != 4 {
        return None;
    }
    match tick {
        7..=11 => Some([296, 266, 241, 221, 206][tick as usize - 7]),
        12..=41 => Some(201),
        42 => Some(120),
        43 => Some(40),
        _ => None,
    }
}

impl Partner {
    // Escort maximum HP is at +0xe, unlike combat NPCs (+0x1c).
    // Current HP can survive the end of a quest. Require a live record.
    fn escort_hp(read: impl Fn(u32) -> Option<u16>) -> Option<(u16, u16)> {
        let hp = read(0x2a)?;
        let max = read(0xe)?;
        (max != 0 && hp <= max).then_some((hp, max))
    }
    pub(crate) fn escort(m: &Memory, s: u32) -> Option<Self> {
        escort_flags(m, s)?;
        let id = half(m, s + 0x91de)?;
        let (hp, max_hp) = Self::escort_hp(|offset| half(m, s + 0x9198 + offset))?;
        let (names, count) = table(m, 1, 1, 32)?;
        if u32::from(id) >= count {
            return None;
        }
        Some(Self {
            id,
            escort: true,
            name: string(m, names + u32::from(id) * 32, 32)?,
            hp,
            max_hp,
        })
    }
    fn read(m: &Memory) -> Option<Self> {
        let s = ptr(m, 0x43e2ac)?;
        let guest = s + 0x9198;
        // 1201 is shared by every combat partner. The NPC ID follows their entire record.
        let species = half(m, guest + 0x46)?;
        if species != 1201 {
            return Self::escort(m, s);
        }
        let id = half(m, s + 0x979c)?;
        if !GUEST_IDS.contains(&id) {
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
            escort: false,
            name,
            hp,
            max_hp,
        })
    }
}

// Recovery availability uses the current fighting party. The reserve
// and the guest partner do not count. IV still lets the cursor inspect
// an unusable item, so leave acceptance to the game.
#[derive(Clone, Copy)]
struct Recipient {
    condition: u16,
    hurt: bool,
    spent: bool,
}

fn recipients(m: &Memory, q: u32) -> Option<[Option<Recipient>; 4]> {
    let first = ptr(m, ptr(m, q)? + 0x1fc0)?;
    let mut party = [None; 4];
    for (i, slot) in party.iter_mut().enumerate() {
        let p = first + 0x288 * i as u32;
        if byte(m, p)? & 0x41 == 1 {
            *slot = Some(Recipient {
                condition: half(m, p + 0x1c6)?,
                hurt: half(m, p + 0x1b4)? != half(m, p + 0x1b6)?,
                spent: half(m, p + 0x1b8)? != half(m, p + 0x1ba)?,
            });
        }
    }
    party.iter().any(Option::is_some).then_some(party)
}

fn can_restore(unit: Recipient, hp: bool, mp: bool, mask: u16) -> bool {
    let status = mask == 0 || unit.condition & mask != 0;
    status && ((!hp && !mp) || (hp && unit.hurt && unit.condition & 2 == 0) || (mp && unit.spent))
}

// USA 0x23dd94. Cures in ItemTable and SkillData encode the same
// condition, including composite cures. Revival has separate eligibility.
pub(crate) fn cure_mask(effect: u8) -> Option<u16> {
    Some(match effect {
        0 => 0,
        9 => 0x200,
        12 => 0x3e0,
        18 => 0x1c0,
        21 => 0x220,
        _ => return None,
    })
}

// Mixed healing spells can cure an ailment even at full HP. Leave
// special effects, resurrection and unknown targeting to the guest.
fn healing_target(units: &[Option<Recipient>; 4], hp: bool, effect: u8) -> Option<bool> {
    let mask = cure_mask(effect)?;
    if !hp && mask == 0 {
        return None;
    }
    Some(
        units.iter().flatten().any(|unit| {
            unit.condition & 2 == 0 && ((hp && unit.hurt) || unit.condition & mask != 0)
        }),
    )
}

fn usable(
    m: &Memory,
    record: u32,
    party: &[Option<Recipient>; 4],
    fallen: impl FnOnce() -> Option<bool>,
) -> Option<bool> {
    // Skill stones use the underlying spell predicate.
    if half(m, record + 0x62)? != 0 {
        return None;
    }
    let hp = half(m, record + 0x64)? != 0 || byte(m, record + 0x68)? != 0;
    let mp = half(m, record + 0x66)? != 0 || byte(m, record + 0x69)? != 0;
    let effect = byte(m, record + 0x6a)? & 0x7f;
    // Defeated demons leave the active slots before the next command.
    if effect == 1 {
        return fallen();
    }
    let mask = cure_mask(effect)?;
    Some(
        party
            .iter()
            .flatten()
            .any(|&unit| can_restore(unit, hp, mp, mask)),
    )
}

fn battle_item(m: &Memory, q: u32, index: u32, (base, n): (u32, u32)) -> Option<(u32, u32)> {
    let id = u32::from(half(m, q + 0x440 + 2 * index)?);
    if !(1..=n).contains(&id) {
        return None;
    }
    let record = base + 128 * (id - 1);
    (u32::from(half(m, record + 96)?) == id).then_some((id, record))
}

// Keep the selected command independent of the current roster focus. What it
// does and whom it reaches have a line each, as on the lower screen.
pub(crate) fn revival_help(m: &Memory, q: u32) -> Option<[String; 2]> {
    if m.plain_read32(q + 8)? == 20 {
        let actor = m.plain_read32(q + 0x1c)?;
        let count = m.plain_read32(q + 0x1f4)? as usize;
        let row = m.plain_read32(q + 0x1f8)? as usize;
        let window = skill_window(count, m.plain_read32(q + 0x1fc)? as usize, row)?;
        let (ids, basic) = skill_ids(m, q, actor, count)?;
        let id = *ids.get((window.start + row).checked_sub(basic)?)?;
        let help = skill_help(m, id).unwrap_or_default();
        return Some(crate::status::split(&help));
    }
    // Mode 21 keeps the absolute item index even when stock is reordered.
    let index = m.plain_read32(q + 0x2f4)?;
    if index >= m.plain_read32(q + 0x2bc)?.min(124) {
        return None;
    }
    let (id, record) = battle_item(m, q, index, table(m, 8, 1, 128)?)?;
    let help = crate::camp::description(m, id, record).unwrap_or_default();
    Some(crate::status::split(&help))
}
fn items(m: &Memory, q: u32, battle: &mut Battle) -> Option<(Vec<Entry>, usize)> {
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
    let party = recipients(m, q);
    let fallen = std::cell::OnceCell::new();
    let has_fallen = || *fallen.get_or_init(|| crate::camp::Patients::has_fallen(m, s));
    let mut dimmed = 0;
    for i in start..start + visible {
        let (id, record) = battle_item(m, q, i, (base, n))?;
        if i == start + row {
            selected = Some((id, record));
        }
        let name = string(m, record, 32)?;
        let owned = half(m, s + 0x9962 + 2 * id)?;
        if party
            .as_ref()
            .and_then(|p| usable(m, record, p, has_fallen))
            == Some(false)
        {
            dimmed |= 1 << (i - start);
        }
        rows.push(Entry {
            rank: 0,
            name,
            icon: byte(m, record + 108).map(u16::from),
            detail: format!("×{owned}"),
            id: None,
        });
    }
    let (id, record) = selected?;
    battle.first = start as usize;
    battle.total = count as usize;
    battle.dimmed = dimmed;
    battle.help = crate::camp::description(m, id, record).unwrap_or_default();
    Some((rows, row as usize))
}
// Ordinary Talk commands use App bits 46..51 in BattleComTable order.
// Scout+ and Expert Scout modify negotiation without adding menu rows.
fn talk_ids(apps: u16, count: u32, row: u32) -> Option<impl Iterator<Item = u32>> {
    let mask = (apps >> 6) & 0x3f;
    if row >= count || count != mask.count_ones() {
        return None;
    }
    Some((0..6).filter(move |i| mask & (1 << i) != 0))
}

fn talk(m: &Memory, q: u32, battle: &mut Battle) -> Option<(Vec<Entry>, usize)> {
    let count = m.plain_read32(q + 0x320)?;
    let row = m.plain_read32(q + 0x324)?;
    let p = ptr(m, 0x43e2ac)? + 0x981e + 5;
    let apps = u16::from_le_bytes([byte(m, p)?, byte(m, p + 1)?]);
    let ids = talk_ids(apps, count, row)?;
    let (base, n) = table(m, 22, 2, 100)?;
    let mut entries = Vec::with_capacity(count as usize);
    let mut help = String::new();
    for id in ids {
        let p = base + 100 * id;
        if id >= n || u32::from(byte(m, p)?) != id {
            return None;
        }
        if entries.len() == row as usize {
            help = string(m, p + 19, 80)?;
        }
        entries.push(Entry {
            rank: 0,
            name: string(m, p + 1, 18)?,
            icon: Some(14),
            detail: String::new(),
            id: None,
        });
    }
    battle.help = help;
    Some((entries, row as usize))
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
    /// The commands on the lower screen, whether it takes them or not.
    pub(crate) fn menu(&self) -> &[String] {
        if self.commands.is_empty() {
            &self.waiting
        } else {
            &self.commands
        }
    }

    /// Nothing can be chosen for a moment, though all of it is there: the turn
    /// goes on to the next of them, or the items or the words are on their way.
    fn busy(&self) -> bool {
        !self.auto && self.actor < 4 && matches!(self.mode, 11 | 13 | 23)
    }

    pub(crate) fn partner_acting(&self) -> bool {
        self.actor == 4
            && (self.mode == 31 || self.auto && self.mode == 32)
            && self.partner.as_ref().is_some_and(|p| !p.escort && p.hp > 0)
    }

    pub(crate) fn command_actor(&self) -> Option<usize> {
        // Next leaves the outgoing actor lit through phase 23. Its menu
        // already closed, so this phase must stay out of the input path.
        (!self.auto
            && self.actor < 4
            && matches!(self.mode, 1 | 8 | 10 | 12 | 18 | 19 | 23 | 34 | 35))
        .then_some(self.actor)
    }

    // A member's menu slides in over phases 16, 17 and 9, before it takes any
    // input. The guest already has its skill list on the cards.
    pub(crate) fn opening_actor(&self) -> Option<usize> {
        (!self.auto && self.actor < 4 && matches!(self.mode, 9 | 16 | 17)).then_some(self.actor)
    }

    pub fn tag(&self) -> (&'static str, usize) {
        if self.auto {
            return ("auto_battle", 0);
        }
        match self.mode {
            1 => ("battle", self.row),
            2 => ("battle_effects", 0),
            4 if !self.commands.is_empty() => ("battle_analyze", self.row),
            8 => ("skills", self.first + self.selected),
            10 => ("items", self.first + self.selected),
            12 => ("talk", self.selected),
            19 => ("target", self.first + self.selected),
            34 => (
                "ally",
                match self.target {
                    Some(AllyTarget::Single(slot)) => slot,
                    _ => 0,
                },
            ),
            35 => ("allies", self.first + self.selected),
            _ => ("combat", 0),
        }
    }
    pub fn read(m: &Memory) -> Option<View> {
        let q = ptr(m, 0x439ca8)? + 0x54a0;
        if ptr(m, q)? != ptr(m, 0x435d90)? {
            return None;
        }
        let mode = m.plain_read32(q + 8)?;
        // The placement strip (including Zoom) lingers over the Summon
        // cut-in until the next turn. There is no longer a grid to control.
        if mode == 27
            && ptr(m, 0x43dcf0).is_some_and(|g| !matches!(m.plain_read32(g + 0x1c), Some(14 | 21)))
        {
            return Some(View::Hidden);
        }
        if matches!(mode, 27..=29 | 16 | 17)
            && ptr(m, 0x43da2c)
                .is_some_and(|r| matches!(m.plain_read32(r + 0x49c), Some(0x70004 | 0x80004)))
        {
            let mut b = Self::panel(m, q, mode)?;
            // A new stock index is published before its card appears.
            // Respect the live vacancy bytes, not the old formation.
            if mode == 27 && ptr(m, 0x43dcf0).is_some() {
                // The outgoing command sheet precedes the new stock.
                // Still show the actual parents until they are removed.
                b.order = [None; 4];
                return Some(View::Battle(b));
            }
            b.members
                .retain(|(slot, _)| byte(m, q + 0x891 + *slot as u32) != Some(1));
            // The turn numbers come back as the new card drops in.
            if matches!(mode, 27 | 28) {
                b.order = [None; 4];
            }
            return Some(View::Battle(b));
        }
        // The dialogue strip persists between negotiations and partner
        // lines. Hide text is valid even during an OK-only handoff.
        if crate::ui::talking(m) {
            if let Some(View::Actions(keys)) = crate::game::read_actions(m, true) {
                return Some(View::Actions(keys));
            }
        }
        Self::panel(m, q, mode).map(View::Battle)
    }

    /// The party as a demon talks, and whether it was just hit or healed.
    pub(crate) fn toll(m: &Memory) -> Option<(Self, bool)> {
        let hud = ptr(m, 0x439ca8)?;
        let q = hud + 0x54a0;
        if ptr(m, q)? != ptr(m, 0x435d90)? || !crate::ui::talking(m) {
            return None;
        }
        let b = Self::panel(m, q, m.plain_read32(q + 8)?)?;
        let hits = crate::damage::Feedback::read(hud, |a| m.plain_read32(a));
        Some((b, hits.iter().any(|hit| hit.amount != 0)))
    }

    pub(crate) fn enemy_grid(m: &Memory, q: u32, mode: u32) -> Option<crate::targets::Targets> {
        crate::targets::Targets::read(
            mode,
            q,
            ptr(m, 0x435d90)?,
            |id| {
                table(m, 0, 0, 148).is_some_and(|(p, n)| {
                    u32::from(id) < n && byte(m, p + 148 * u32::from(id) + 2) == Some(0x37)
                })
            },
            |a| m.plain_read32(a),
        )
    }

    fn analyze_cursor(m: &Memory) -> Option<usize> {
        let z = ptr(m, 0x43dd24)?;
        if m.plain_read32(z + 0x744)? != 2 || m.plain_read32(z + 0x798)? != 2 {
            return None;
        }
        let row = m.plain_read32(z + 0x7a8)?;
        (row < 2).then_some(row as usize)
    }

    fn panel(m: &Memory, q: u32, mode: u32) -> Option<Self> {
        let actor = m.plain_read32(q + 0x1c)?;
        let members = party(m)?;
        let order = turn_order(std::array::from_fn(|i| {
            half(m, q + 0x34 + i as u32 * 2).unwrap_or(u16::MAX)
        }));
        let enemies = if mode == 19 {
            Self::enemy_grid(m, q, mode)
        } else {
            None
        };
        let mut b = Self {
            auto: auto_battle(m),
            enemies,
            order,
            members,
            partner: Partner::read(m),
            partner_x: partner_x(mode, actor, m.plain_read32(q + 4).unwrap_or(0)),
            help: String::new(),
            mode,
            actor: actor as usize,
            row: 0,
            commands: Vec::new(),
            waiting: Vec::new(),
            list: Vec::new(),
            first: 0,
            total: 0,
            dimmed: 0,
            selected: 0,
            target: None,
            keys: Vec::new(),
            strip: Vec::new(),
            changes: Default::default(),
        };
        if !b.auto && strip_mode(mode) {
            if let Some(View::Actions(keys)) = crate::game::read_actions(m, true) {
                b.strip = keys;
            }
        }
        if b.command_actor().is_some() {
            if let Some(hud) = ptr(m, 0x439ca8) {
                b.changes = changes(hud, |a| m.plain_read32(a));
            }
        }
        if mode == 4 {
            // Analyze has its own two-row task. The command grid behind it
            // still retains the cursor and shortcuts used before Y.
            if let Some(row) = Self::analyze_cursor(m) {
                b.row = row;
                b.commands = vec!["Enemy".into(), "Demon".into()];
                if let Some(View::Actions(keys)) = crate::game::read_actions(m, true) {
                    b.keys = keys;
                }
                if let Some(root) = ptr(m, 0x43da2c) {
                    b.help = string(m, root + 0x4d0, 64).unwrap_or_default();
                }
            }
            return Some(b);
        }
        if mode == 2 && !b.auto {
            if let Some(View::Actions(keys)) = crate::game::read_actions(m, true) {
                b.keys = keys;
            }
            return Some(b);
        }
        let opening = b.opening_actor().is_some();
        if opening {
            // After a summon the keys can still be those of its strip.
            if let Some(View::Actions(keys)) = crate::game::read_actions(m, true) {
                if keys.iter().any(|key| key.1 == "Auto") {
                    b.strip = keys;
                }
            }
        }
        let busy = b.busy();
        if b.auto
            || actor >= 4
            || !(opening || busy || matches!(mode, 1 | 8 | 10 | 12 | 18 | 19 | 34 | 35))
        {
            return Some(b);
        }
        let rail = q + actor * 0x64;
        let count = m.plain_read32(rail + 0x80)?;
        let row = m.plain_read32(rail + 0x90)? as usize;
        let Some(commands) = commands(m, q, actor, count) else {
            return Some(b);
        };
        let Some(&command) = commands.get(row) else {
            return Some(b);
        };
        if opening || busy {
            b.row = row;
            b.waiting = commands.iter().map(|s| s.to_string()).collect();
        }
        if busy {
            return Some(b);
        }
        if opening {
            // Only to be looked at: there is nothing to choose from yet.
            if command == "Skill" {
                if let Some((labels, selected)) = skills(m, q, &mut b, false) {
                    b.selected = selected;
                    b.list = labels;
                }
            }
            return Some(b);
        }
        b.row = row;
        if let Some(View::Actions(keys)) = actions(m) {
            b.keys = keys
        }
        // Phase 18 is the twenty-tick lead-in. Keep the pending action but retire all list hits.
        let target = matches!(mode, 18 | 19 | 34 | 35);
        if mode == 18 {
            b.keys.clear();
        }
        if !target {
            b.commands = commands.iter().map(|s| s.to_string()).collect()
        }
        b.target = match mode {
            34 => m
                .plain_read32(q + 0x3b0)
                .filter(|&x| x < 4)
                .map(|x| AllyTarget::Single(x as usize)),
            35 => m
                .plain_read32(q + 0x41c)
                .map(|marks| AllyTarget::Group(marks.to_le_bytes())),
            _ => None,
        };
        let grid = match (command, mode) {
            ("Skill", 8 | 18 | 19 | 34 | 35) => skills(m, q, &mut b, target),
            ("Item", 10 | 18 | 19 | 34 | 35) => items(m, q, &mut b),
            ("Talk", 12 | 18 | 19) => talk(m, q, &mut b),
            _ => None,
        };
        if let Some((labels, selected)) = grid {
            b.selected = selected;
            b.total = b.total.max(labels.len());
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

/// While the game takes orders. Its keys stay on the lower screen through the
/// moves and the turn of the enemy too, when none of them does anything.
fn strip_mode(mode: u32) -> bool {
    matches!(
        mode,
        1 | 2 | 4 | 8 | 10 | 11 | 12 | 13 | 18 | 19 | 23 | 34 | 35
    )
}

/// What a move would heal, and what it takes. The game works both out for the
/// gauges of its cards.
fn changes(hud: u32, read: impl Fn(u32) -> Option<u32>) -> [[i32; 2]; 4] {
    std::array::from_fn(|slot| {
        [0x58c0, 0x58d0].map(|part| {
            let change = read(hud + part + 4 * slot as u32).unwrap_or(0) as i32;
            if change.unsigned_abs() < 10_000 {
                change
            } else {
                0
            }
        })
    })
}

// The fifth recipient has no floating damage counter. Its strip flashes
// on the FX timer while the prior HP is still latched. Read the guest
// timer so a checkpoint in the middle of a hit resumes at the right phase.
fn partner_flash(fx: u32, hp: u16, read: impl Fn(u32) -> Option<u32>) -> u8 {
    if read(fx + 4).map(|v| v as u8) != Some(1)
        || read(fx + 0x120).is_none_or(|pair| (pair >> 16) <= u32::from(hp))
    {
        return 0;
    }
    match read(fx + 0x44) {
        Some(tick @ 1..=20) => (tick % 14).abs_diff(7) as u8,
        _ => 0,
    }
}

/// What a hit took from a member, as their gauges show it: all of it for a
/// while, then less and less.
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub struct Drain {
    /// The HP and MP from before.
    before: [u16; 2],
    /// How much of it is still there, in tenths.
    tenths: u8,
}

impl Drain {
    fn read(fx: u32, read: impl Fn(u32) -> Option<u32>) -> [Self; 5] {
        let half = |at: u32| {
            let word = read(at & !3).unwrap_or(0);
            (word >> (8 * (at & 2))) as u16
        };
        let active = |i: u32| read(fx + (i & !3)).is_some_and(|w| w >> (8 * (i & 3)) & 255 == 1);
        std::array::from_fn(|slot| {
            let i = slot as u32;
            match read(fx + 0x34 + 4 * i) {
                Some(step @ 1..=19) if active(i) => Self {
                    before: [0x11a, 0x124].map(|at| half(fx + at + 2 * i)),
                    tenths: 20 - step.max(10) as u8,
                },
                _ => Self::default(),
            }
        })
    }

    /// How far gauge `n` still reaches with so much left, if any further.
    pub fn reach(self, n: usize, now: u16) -> Option<u16> {
        let lost = self.before[n].checked_sub(now).filter(|lost| *lost > 0)?;
        Some(now + (u32::from(lost) * u32::from(self.tenths) / 10) as u16)
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
pub struct Effects {
    /// The fifth is whoever fights along.
    pub drains: [Drain; 5],
    pub partner_jolt: i32,
    pub partner_flash: u8,
    pub smirks: [crate::smirk::Frame; 4],
    pub damage: [crate::damage::Feedback; 8],
    pub labels: [Option<crate::damage::HitLabel>; 9],
}
/// How much light the outline of a card adds: the slow pulse under a menu, from
/// 0 to 0.8, and the quick one while a move plays, from a half to 1. The game
/// keeps both going through the whole fight, whether they show or not.
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub struct Outline {
    pub menu: f32,
    pub acting: f32,
}

impl Outline {
    fn read(base: u32, read: impl Fn(u32) -> Option<u32>) -> Self {
        let [menu, acting] = [0x252c, 0x2a18].map(|offset| {
            let light = read(base + offset).map_or(0., f32::from_bits);
            // It is added up step by step, and ends a little above 1.
            if (0.0..1.05).contains(&light) {
                light.min(1.)
            } else {
                0.
            }
        });
        Self { menu, acting }
    }
}

#[derive(Default)]
pub struct FeedbackQueue {
    lines: [Outline; 4],
    line: Outline,
    history: [Effects; 4],
    slots: [Option<u8>; 4],
    next: Effects,
    pub visible: Effects,
}
impl FeedbackQueue {
    // Sample even without a present. At 3920 the sprite is already half
    // opaque, while the lower display first shows that pose at 3924.
    pub fn sample(&mut self, view: &View, m: &Memory, tick: u64) {
        let View::Battle(b) = view else {
            *self = Self::default();
            return;
        };
        if let Some(base) = ptr(m, 0x439ca8) {
            let mut slots = [None; 4];
            for (slot, hero) in &b.members {
                slots[*slot] = Some(hero.unit);
            }
            for (i, owner) in slots.iter().enumerate() {
                if *owner != self.slots[i] {
                    for effects in &mut self.history {
                        effects.smirks[i] = Default::default();
                    }
                }
            }
            self.slots = slots;
            let now = Effects {
                drains: Drain::read(base + 0x54a0 + 0x77c, |a| m.plain_read32(a)),
                partner_jolt: m
                    .plain_read32(base + 0x54a0 + 0x77c + 0xb0)
                    .filter(|_| b.partner.is_some())
                    .map_or(0, crate::ui::jolt),
                partner_flash: b.partner.as_ref().map_or(0, |p| {
                    partner_flash(base + 0x54a0 + 0x77c, p.hp, |a| m.plain_read32(a))
                }),
                smirks: std::array::from_fn(|i| {
                    let active = b.members.iter().any(|(slot, h)| *slot == i && h.smirk);
                    crate::smirk::Frame::read(m, base, i, active)
                }),
                damage: crate::damage::Feedback::read(base, |a| m.plain_read32(a)),
                labels: crate::damage::HitLabel::read(base, |a| m.plain_read32(a)),
            };
            self.next = std::mem::replace(&mut self.history[tick as usize % 4], now);
            let line = Outline::read(base, |a| m.plain_read32(a));
            self.line = std::mem::replace(&mut self.lines[tick as usize % 4], line);
        }
    }

    /// Changes every other tick, so it is not among what repaints the cards.
    pub fn outline(&self) -> Outline {
        self.line
    }
    pub fn latch(&mut self) -> bool {
        std::mem::replace(&mut self.visible, self.next) != self.next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_a_hit_took_runs_out_of_the_gauges() {
        let fx = 0x5c1c;
        let at = |step| {
            move |a: u32| match a - fx {
                0 => Some(0x0100),
                0x38 => Some(step),
                // The HP of the second and the third, and the MP of the
                // first and the second.
                0x11c => Some(0x7d_0064),
                0x124 => Some(0x19_003d),
                _ => Some(0),
            }
        };
        let [first, hit, third, ..] = Drain::read(fx, at(3));
        assert_eq!([first, third], [Drain::default(); 2]);
        assert_eq!((hit.before, hit.tenths), ([100, 25], 10));
        assert_eq!(hit.reach(0, 80), Some(100));
        assert_eq!(hit.reach(1, 25), None);
        // A heal took nothing.
        assert_eq!(hit.reach(0, 120), None);
        assert_eq!(Drain::read(fx, at(15))[1].reach(0, 80), Some(90));
        assert_eq!(Drain::read(fx, at(20))[1], Drain::default());
        // Whoever fights along comes after the four.
        let partner = |a: u32| match a - fx {
            4 => Some(1),
            0x44 => Some(12),
            0x120 => Some(150 << 16),
            _ => Some(0),
        };
        assert_eq!(Drain::read(fx, partner)[4].reach(0, 100), Some(140));
    }

    #[test]
    fn a_move_shows_what_it_heals_and_takes() {
        let hud = 0x100;
        let read = |a| match a - hud {
            0x58c4 => Some(24),
            0x58dc => Some(-5i32 as u32),
            // Not a number of points.
            0x58c0 => Some(0x3f80_0000),
            _ => Some(0),
        };
        assert_eq!(changes(hud, read), [[0, 0], [24, 0], [0, 0], [0, -5]]);
        assert_eq!(changes(hud, |_| None), [[0; 2]; 4]);
    }

    #[test]
    fn tsukiji_uses_trial_maximum_and_ignores_residual_hp_after_leaving() {
        let flags = |id| {
            escort_record(id, 4, |off| match off {
                0 => Some(675),
                4 => Some(3),
                8 => Some(7),
                16 => Some(671),
                20 => Some(2),
                _ => None,
            })
        };
        assert_eq!(flags(675), Some(3));
        assert_eq!(flags(671), Some(2));
        assert_eq!(flags(7), None);
        assert_eq!(flags(0), None);
        let read = |hp| {
            Partner::escort_hp(|off| match off {
                0 => Some(1720),
                0xe => Some(2000),
                0x1c => Some(0),
                0x2a => Some(hp),
                _ => None,
            })
        };
        assert_eq!(read(2000), Some((2000, 2000)));
        assert_eq!(read(1827), Some((1827, 2000)));
        assert_eq!(read(2001), None);
        assert_eq!(command_labels(0x140, 2).unwrap(), ["Flee", "Next"]);
    }
    #[test]
    fn an_outline_stays_lit_at_the_top_of_its_pulse() {
        let read = |menu: f32, acting: f32| {
            Outline::read(0, |off| match off {
                0x252c => Some(menu.to_bits()),
                0x2a18 => Some(acting.to_bits()),
                _ => None,
            })
        };
        let lit = |menu, acting| Outline { menu, acting };
        assert_eq!(read(0.02, 0.5), lit(0.02, 0.5));
        // Ten steps of 0.05 up from a half, as the game adds them.
        let top = (0..10).fold(0.5f32, |sum, _| sum + 0.05);
        assert!(top > 1.);
        assert_eq!(read(0.8, top), lit(0.8, 1.));
        assert_eq!(read(f32::NAN, 7.), lit(0., 0.));
    }

    #[test]
    fn supporting_samurai_flash_tracks_only_a_live_hp_loss() {
        let sample = |active, hp, tick| {
            partner_flash(0, hp, |off| match off {
                4 => Some(active),
                0x120 => Some((265 << 16) | 281),
                0x44 => Some(tick),
                _ => None,
            })
        };
        for (tick, light) in [(1, 6), (7, 0), (14, 7), (20, 1), (21, 0)] {
            assert_eq!(sample(1, 42, tick), light);
        }
        assert_eq!(sample(1, 265, 14), 0);
        assert_eq!(sample(0, 42, 14), 0);
    }

    #[test]
    fn partner_slide_uses_the_live_assist_clock_only() {
        for (tick, expected) in [
            (6, None),
            (7, Some(296)),
            (13, Some(201)),
            (41, Some(201)),
            (42, Some(120)),
            (43, Some(40)),
            (44, None),
        ] {
            assert_eq!(partner_x(31, 4, tick), expected);
            assert_eq!(partner_x(32, 4, tick), None);
            assert_eq!(partner_x(31, 0, tick), None);
        }
    }

    #[test]
    fn healing_items_use_live_vitals_and_curable_conditions() {
        let mut unit = Recipient {
            condition: 0,
            hurt: false,
            spent: true,
        };
        assert!(!can_restore(unit, true, false, 0));
        assert!(can_restore(unit, true, true, 0));
        assert!(!can_restore(unit, false, false, 0x220));
        unit.condition = 0x20;
        assert!(can_restore(unit, false, false, 0x220));
        assert!(!can_restore(unit, false, false, 0x1c0));
        unit.hurt = true;
        assert!(can_restore(unit, true, false, 0));
        unit.condition = 2;
        assert!(!can_restore(unit, true, false, 0));
    }
    #[test]
    fn healing_skill_requires_a_living_recipient_in_the_current_party() {
        let full = Recipient {
            condition: 0,
            hurt: false,
            spent: true,
        };
        let mut slots = [
            Some(full),
            None,
            Some(Recipient {
                condition: 2,
                hurt: true,
                ..full
            }),
            Some(full),
        ];
        assert_eq!(healing_target(&slots, true, 0), Some(false));
        slots[3] = Some(Recipient { hurt: true, ..full });
        assert_eq!(healing_target(&slots, true, 0), Some(true));
        assert_eq!(healing_target(&slots, false, 18), Some(false));
        slots[3] = Some(Recipient {
            condition: 0x40,
            ..full
        });
        assert_eq!(healing_target(&slots, true, 0), Some(false));
        assert_eq!(healing_target(&slots, false, 18), Some(true));
        assert_eq!(healing_target(&slots, true, 12), Some(true));
        assert_eq!(healing_target(&slots, true, 1), None);
    }
    #[test]
    fn shoot_pushes_agi_past_the_first_six_rows() {
        let skills = ["Attack", "Shoot", "Bufu", "Zan", "Zio", "Dia", "Agi"];
        for (start, row, expected) in [
            (0, 0, "Attack"),
            (1, 5, "Agi"),
            (1, 4, "Dia"),
            (1, 0, "Shoot"),
        ] {
            let window = skill_window(skills.len(), start, row).unwrap();
            assert_eq!(skills[window][row], expected);
        }
        assert_eq!(skill_window(10, 4, 5), Some(4..10));
        assert_eq!(skill_window(7, 1, 6), None);
        assert_eq!(skill_window(7, usize::MAX, 1), None);
    }
    #[test]
    fn low_mp_dims_only_unaffordable_rows_after_basic_attacks() {
        assert_eq!(unavailable_skill(0x400, Some(0), 5, 1), 2);
        assert_eq!(unavailable_skill(0x400, Some(5), 5, 2), 0);
        assert_eq!(unavailable_skill(0x400, Some(5), 9, 9), 1 << 9);
        assert_eq!(unavailable_skill(0x400, Some(0), 0, 1), 0);
        assert_eq!(unavailable_skill(0x400, None, 5, 2), 0);
    }
    #[test]
    fn estoma_sword_can_be_inspected_but_not_cast_in_combat() {
        // Archangel, 57 MP. Attack just scrolled off the top.
        assert_eq!(unavailable_skill(0x22026c, Some(57), 25, 5) >> 1, 1 << 4);
        assert_eq!(unavailable_skill(0x22046b, Some(57), 15, 6), 0); // Tarukaja
        assert_eq!(unavailable_skill(0x22064a, Some(5), 5, 1), 0); // Dia in either menu
    }
    #[test]
    fn actor_and_passives_change_the_four_command_strip() {
        assert_eq!(
            command_labels(0x14a, 4).unwrap(),
            ["Skill", "Item", "Flee", "Next"]
        );
        assert_eq!(
            command_labels(0x162, 4).unwrap(),
            ["Skill", "Swap", "Flee", "Next"]
        );
        assert_eq!(
            command_labels(0x16a, 5).unwrap(),
            ["Skill", "Item", "Swap", "Flee", "Next"]
        );
        assert_eq!(command_labels(0x142, 3).unwrap(), ["Skill", "Flee", "Next"]);
        assert_eq!(command_labels(0x17a, 6).unwrap()[2], "Talk");
        assert_eq!(command_labels(0x1fa, 7).unwrap()[5], "Fusion");
        assert!(command_labels(0x162, 3).is_none());
        assert!(command_labels(0, 0).is_none());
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

pub(crate) fn active_skill_record(m: &Memory, id: u32) -> Option<u32> {
    let (base, count) = table(m, 4, 0, 104)?;
    if !(1..=count).contains(&id) {
        return None;
    }
    Some(base + (id - 1) * 104)
}

fn skill_info(m: &Memory, id: u32) -> Option<u32> {
    m.plain_read32(active_skill_record(m, id)? + 40)
}

// The second SkillData section holds passive traits, all shown with
// the same ring in status, skill changes, fusion and lessons.
pub(crate) fn skill_icon(m: &Memory, id: u32) -> Option<u16> {
    match id {
        401..=500 => Some(49),
        _ => Some(u16::from(skill_flags(m, id)? & 31)),
    }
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

pub(crate) fn damage_element(value: u32) -> Option<&'static str> {
    Some(match value {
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
    })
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
        let element = damage_element((flags >> 12) & 31)?;
        desc = desc.replace("<help_prm 14>", element);
    }
    (!desc.contains('<') && desc != "Dummy").then_some(desc)
}

#[cfg(test)]
mod help_tests {
    use super::*;

    #[test]
    fn talk_selection_tracks_unlocked_commands_and_skips_enhancements() {
        let ids = |bits, n, row| talk_ids(bits, n, row).map(|i| i.collect::<Vec<_>>());
        assert_eq!(ids(0x0040, 1, 0), Some(vec![0]));
        assert_eq!(ids(0x0440, 2, 1), Some(vec![0, 4]));
        assert_eq!(ids(0x04c0, 3, 2), Some(vec![0, 1, 4]));
        assert_eq!(ids(0xffc0, 6, 5), Some((0..6).collect()));
        assert_eq!(ids(0x0440, 1, 0), None);
        assert_eq!(ids(0x0040, 1, 1), None);
    }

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
