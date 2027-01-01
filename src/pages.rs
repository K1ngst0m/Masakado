//! Live IV menus. Only expose commands identified for the active controller.
use crate::game::{ptr, string, View};
use zakuro_core::memory::Memory;

pub(crate) fn half(m: &Memory, a: u32) -> Option<u16> {
    Some((m.plain_read32(a & !3)? >> ((a & 2) * 8)) as u16)
}
#[derive(Debug, Clone, PartialEq)]
pub struct Hero {
    pub species: u16,
    pub smirk: bool,
    pub ailments: u16,
    // Zero for Flynn, then one plus the persistent stock index.
    pub unit: u8,
    pub name: String,
    pub hp: u16,
    pub max_hp: u16,
    pub mp: u16,
    pub max_mp: u16,
    pub level: u16,
}
// USA 0x289010 truncates one percent in 12-bit fixed point before
// multiplying by twenty. This makes 20/100 red but 22/110 white.
pub(crate) fn low_hp(hp: u16, max: u16) -> bool {
    let percent = u32::from(max) * 4096 / 100;
    u32::from(hp) * 4096 <= (percent * 20).max(4096)
}

#[test]
fn low_hp_preserves_fixed_point_boundaries() {
    for (last, max) in [
        (1, 4),
        (15, 77),
        (20, 100),
        (21, 110),
        (23, 117),
        (25, 125),
        (30, 155),
        (13106, 65535),
    ] {
        assert!(low_hp(last, max));
        assert!(!low_hp(last + 1, max));
    }
}
// Poison, Panic, Sleep, Medusa's gaze and Sick. Smirk has its own light and badge.
const VISIBLE_AILMENTS: u16 = 0x20 | 0x40 | 0x80 | 0x100 | 0x200;

impl Hero {
    pub fn read(m: &Memory) -> Option<Self> {
        let p = ptr(m, 0x43e2ac)?;
        let name = string(m, p + 0xdc, 16)?;
        let (hp, max_hp, mp, max_mp, level) = (
            half(m, p + 0xba)?,
            half(m, p + 0xac)?,
            half(m, p + 0xbc)?,
            half(m, p + 0xae)?,
            u16::from(byte(m, p + 0x106)?),
        );
        if name.is_empty() || hp > max_hp || mp > max_mp || max_hp == 0 || level == 0 {
            return None;
        }
        Some(Self {
            species: 0,
            ailments: half(m, p + 0x102)? & VISIBLE_AILMENTS,
            unit: 0,
            smirk: half(m, p + 0x102)? & 0x10 != 0,
            name,
            hp,
            max_hp,
            mp,
            max_mp,
            level,
        })
    }
}
// USA 0x214b68 reads one byte for the level. The next byte is
// the ending history (0x214c24), not its high byte. 0x2151dc gives
// the cycle counter precedence over the initial Clear Data badge.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FileProgress {
    pub endings: u8,
    pub cycles: u16,
}
impl FileProgress {
    pub fn label(self) -> String {
        if self.cycles != 0 {
            format!("Cycle {}", u32::from(self.cycles) + 1)
        } else if self.endings != 0 {
            "Clear Data".into()
        } else {
            String::new()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub party: [u16; 4],
    pub name: String,
    pub level: u8,
    pub progress: FileProgress,
    pub seconds: u32,
    pub place: String,
}
#[derive(Debug, Clone, PartialEq)]
pub struct FilePrompt {
    pub slot: usize,
    pub saving: bool,
    pub record: Option<Slot>,
    pub answers: Option<(Vec<String>, usize)>,
    pub keys: Vec<crate::game::Action>,
}

fn file_message_keys(strip: Option<View>) -> Vec<crate::game::Action> {
    use crate::game::Action;
    use zakuro_core::services::hid::PadState as Pad;
    let Some(View::Actions(mut keys)) = strip else {
        return Vec::new();
    };
    // Before the overwrite cursor goes live the old slot strip survives,
    // but only A advances the notice. Cancel belongs to the answers alone.
    if keys == [Action(Pad::B, "Back"), Action(Pad::A, "OK")] {
        keys.remove(0);
    } else if keys.contains(&Action(Pad::B, "Cancel")) {
        keys.clear();
    }
    keys
}

#[test]
fn storage_notice_does_not_inherit_picker_or_confirmation_shortcuts() {
    use crate::game::Action;
    use zakuro_core::services::hid::PadState as Pad;
    let ok = Action(Pad::A, "OK");
    let keys = |v| file_message_keys(Some(View::Actions(v)));
    assert_eq!(keys(vec![Action(Pad::B, "Back"), ok.clone()]), [ok.clone()]);
    assert!(keys(vec![Action(Pad::B, "Cancel"), ok]).is_empty());
    let done = vec![Action(Pad::L, "Auto"), Action(Pad::A, "Next")];
    assert_eq!(keys(done.clone()), done);
}

pub fn files(m: &Memory) -> Option<View> {
    let f = ptr(m, 0x44de2c)?;
    let table = ptr(m, 0x493c00)?;
    let phase = m.plain_read32(f + 8)?;
    if !matches!(phase, 2 | 5 | 8) || m.plain_read32(table)? != u32::from_le_bytes(*b"TBCR") {
        return None;
    }
    let saving = match m.plain_read32(f + 0x34)? {
        0 => true,
        1 => false,
        _ => return None,
    };
    // The save and load tasks share the spinner. +55 remains set through
    // the completion dialogue. +72 is raised when the transfer ends.
    if matches!(phase, 5 | 8) && byte(m, f + 0x55)? == 1 && byte(m, f + 0x72)? == 0 {
        return Some(View::FileTransfer {
            saving,
            step: byte(m, f + 0x58)? & 7,
        });
    }
    if phase == 5 {
        return None;
    }
    let row = m.plain_read32(f + 0x18)? as usize;
    if row >= 2 {
        return None;
    }
    let mut slots = Vec::new();
    let empty = string(m, table + 32 + 84 * saving as u32, 20)?;
    for i in 0..2 {
        if byte(m, f + 0x34c + i)? == 0 {
            slots.push(None);
            continue;
        }
        let at = f + 0x24c + i * 128;
        let name = string(m, at, 16)?;
        let level = byte(m, at + 0x4c)?;
        let seconds = m.plain_read32(at + 0x50)?;
        let place = place(m, half(m, at + 0x58)?, half(m, at + 0x5a)?).unwrap_or_default();
        slots.push(if name.is_empty() || level == 0 {
            None
        } else {
            Some(Slot {
                party: [
                    0,
                    half(m, at + 0x5c)?,
                    half(m, at + 0x5e)?,
                    half(m, at + 0x60)?,
                ],
                name,
                level,
                progress: FileProgress {
                    endings: byte(m, at + 0x4d)?,
                    cycles: half(m, at + 0x66)?,
                },
                seconds,
                place,
            })
        });
    }
    if phase == 8 {
        // Keep the selected file visible while Next owns the message.
        // A prefilled answer cursor must not react to a click yet.
        let (answers, keys) = match crate::game::choices(m) {
            Some(View::Choice {
                rows, row, keys, ..
            }) => (Some((rows, row)), keys),
            _ => (None, file_message_keys(crate::game::actions(m))),
        };
        return Some(View::FilePrompt(FilePrompt {
            slot: row,
            saving,
            record: slots.swap_remove(row),
            answers,
            keys,
        }));
    }
    Some(View::Files {
        slots,
        row,
        saving,
        empty,
    })
}
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    /// Whether all points are given out, and they are to be confirmed.
    pub asks: bool,
    pub help: [String; 2],
    pub keys: Vec<crate::game::Action>,
    pub row: usize,
    pub left: u32,
    pub total: u32,
    pub old: [u16; 7],
    pub new: [u16; 7],
}
// A single victory can advance Flynn and several demons. The results
// controller keeps one record per recipient, followed by count and cursor.
fn reward_offset(count: u32, cursor: u32) -> Option<u32> {
    (count <= 25 && cursor < count).then(|| 0x3654 + cursor * 0x620)
}

fn reward(m: &Memory, r: u32) -> Option<u32> {
    let offset = reward_offset(m.plain_read32(r + 0xcf74)?, m.plain_read32(r + 0xcf78)?)?;
    r.checked_add(offset)
}

#[test]
fn consecutive_level_ups_use_distinct_rewards() {
    assert_eq!(reward_offset(1, 0), Some(0x3654));
    assert_eq!(reward_offset(2, 1), Some(0x3c74));
    assert_eq!(reward_offset(25, 24).unwrap() + 0x620, 0xcf74);
    assert_eq!(reward_offset(2, 2), None);
    assert_eq!(reward_offset(0, 0), None);
    assert_eq!(reward_offset(u32::MAX, u32::MAX - 1), None);
}

// The stat block contains base attributes, maximum HP/MP, then the five
// equipped attributes. The two words after those are current HP/MP.
// Both the prior reward snapshot and live Flynn have this layout.
fn allot_values(read: impl Fn(u32) -> Option<u16>) -> Option<[u16; 7]> {
    let mut values = [0; 7];
    for (value, offset) in values.iter_mut().zip([14, 16, 18, 20, 22, 10, 12]) {
        *value = read(offset)?;
    }
    Some(values)
}

#[test]
fn allocation_uses_equipped_attributes_and_maximum_vitals() {
    let reward = [7, 7, 93, 14, 14, 238, 127, 9, 9, 95, 16, 16, 83, 93];
    let assigned = [7, 7, 98, 14, 14, 245, 130, 9, 9, 100, 16, 16, 245, 130];
    let first = [7, 7, 7, 7, 7, 68, 49, 7, 7, 7, 7, 7, 16, 49];
    for (words, expected) in [
        (reward, [9, 9, 95, 16, 16, 238, 127]),
        (assigned, [9, 9, 100, 16, 16, 245, 130]),
        (first, [7, 7, 7, 7, 7, 68, 49]),
    ] {
        assert_eq!(
            allot_values(|off| words.get(off as usize / 2).copied()),
            Some(expected)
        );
    }
}

pub fn level(m: &Memory) -> Option<View> {
    let r = ptr(m, 0x44dc20)?;
    let stage = m.plain_read32(r + 0x352c)?;
    if stage == 18 && matches!(m.plain_read32(r + 0x3534)?, 1 | 2) {
        // The save has the final balance even before stat allocation.
        // The award screen animates the live 20.12 fixed-point value.
        let points = m.plain_read32(r + 0xd550)? >> 12;
        let keys = match crate::game::read_actions(m, false) {
            Some(View::Actions(keys)) => keys,
            Some(View::ResultNext) => vec![crate::game::Action(
                zakuro_core::services::hid::PadState::A,
                "Next",
            )],
            _ => vec![],
        };
        return Some(View::AppAward(points, keys));
    }
    if stage != 10 {
        return None;
    }
    let record = reward(m, r)?;
    if byte(m, record)? != 255 {
        return None;
    }
    let p = ptr(m, 0x43e2ac)?;
    let phase = m.plain_read32(r + 0x3534)?;
    if phase == 2 {
        // The tutorial can ask a question before stat editing is enabled.
        if let Some(question) = crate::game::choices(m) {
            return Some(question);
        }
    }
    if !matches!(phase, 2..=5) {
        return None;
    }
    let root = ptr(m, 0x43da2c)?;
    let help = [0x4d0, 0x510].map(|off| string(m, root + off, 64).unwrap_or_default());
    let keys = match crate::game::read_actions(m, true) {
        Some(View::Actions(keys)) => keys,
        _ => vec![],
    };
    let left = m.plain_read32(r + 0xcfcc)?;
    let total = m.plain_read32(r + 0xcfd0)?;
    let row = m.plain_read32(r + 0xcff4)? as usize;
    if row >= 5 || left > total || total > 99 {
        return None;
    }
    let old = allot_values(|offset| half(m, record + 0x16 + offset))?;
    let new = allot_values(|offset| half(m, p + 0xa2 + offset))?;
    let stats = Level {
        asks: phase == 4,
        keys,
        help,
        row,
        left,
        total,
        old,
        new,
    };
    if matches!(phase, 2 | 5) {
        // The game has a page of its own for this, before the points are
        // given out and as that page slides away again.
        Some(View::Allot(stats, None))
    } else if phase == 4 {
        // The same question waits for Next before the answer cursor is live.
        let answers = match crate::game::choices(m) {
            Some(View::Choice { rows, row, .. }) if rows.len() == 2 => Some((rows, row)),
            Some(other) => return Some(other),
            None => None,
        };
        Some(View::Allot(stats, answers))
    } else {
        Some(View::Level(stats))
    }
}
pub(crate) fn byte(m: &Memory, a: u32) -> Option<u8> {
    Some(m.plain_read32(a & !3)?.to_le_bytes()[(a & 3) as usize])
}
pub(crate) fn table(m: &Memory, slot: u32, section: u32, stride: u32) -> Option<(u32, u32)> {
    let entry = 0x493830 + 16 * slot;
    let file = ptr(m, entry)?;
    let end = file.checked_add(m.plain_read32(entry + 4)?)?;
    if m.plain_read32(file)? != u32::from_le_bytes(*b"TBCR")
        || section >= m.plain_read32(file + 8)?
    {
        return None;
    }
    let info = file
        .checked_add(m.plain_read32(file + 4)?)?
        .checked_add(m.plain_read32(file + 12 + 4 * section)?)?;
    let base = info.checked_add(16)?;
    if base > end
        || m.plain_read32(info)? != u32::from_le_bytes(*b"TBL1")
        || m.plain_read32(info + 8)? != stride
    {
        return None;
    }
    let size = m.plain_read32(info + 4)?;
    if base.checked_add(size)? > end || size % stride != 0 {
        return None;
    }
    Some((base, size / stride))
}
fn place(m: &Memory, map: u16, sub: u16) -> Option<String> {
    let (base, count) = table(m, 46, 2, 44)?;
    let at = (0..count.min(256))
        .map(|i| base + i * 44)
        .find(|at| half(m, at + 32) == Some(map))?;
    let mut name = string(m, at, 32)?;
    if let Some(section) = area_section(m, map, sub) {
        name.push(' ');
        name.push_str(&section);
    }
    Some(name)
}
pub(crate) fn area_section(m: &Memory, map: u16, sub: u16) -> Option<String> {
    for i in 0..175 {
        let p = 0x448e18 + i * 92;
        if m.plain_read32(p)? == map as u32 && m.plain_read32(p + 4)? == sub as u32 {
            return string(m, p + 28, 64);
        }
    }
    None
}
pub(crate) fn unit(m: &Memory, s: u32, index: u8) -> Option<Hero> {
    if index >= 24 {
        return None;
    }
    let p = s + index as u32 * 0x604;
    let id = half(m, p + 0x162)? as u32;
    let (names, count) = table(m, 1, 1, 32)?;
    if id == 0 || id >= count {
        return None;
    }
    let name = string(m, names + id * 32, 32)?;
    let member = Hero {
        species: id as u16,
        ailments: half(m, p + 0x160)? & VISIBLE_AILMENTS,
        unit: index + 1,
        smirk: half(m, p + 0x160)? & 0x10 != 0,
        name,
        hp: half(m, p + 0x146)?,
        max_hp: half(m, p + 0x12a)?,
        mp: half(m, p + 0x148)?,
        max_mp: half(m, p + 0x12c)?,
        level: byte(m, p + 0x164)? as u16,
    };
    if member.max_hp > 0 && member.hp <= member.max_hp && member.mp <= member.max_mp {
        Some(member)
    } else {
        None
    }
}

/// The species of Flynn, and of the demons with him or in stock.
pub(crate) fn owned(m: &Memory) -> impl Iterator<Item = u16> + '_ {
    let stock = ptr(m, 0x43e2ac)
        .into_iter()
        .flat_map(move |s| (0..24).filter_map(move |i| unit(m, s, i)));
    Hero::read(m).into_iter().chain(stock).map(|h| h.species)
}

pub(crate) fn party(m: &Memory) -> Option<Vec<(usize, Hero)>> {
    let mut members = vec![(0, Hero::read(m)?)];
    let s = ptr(m, 0x43e2ac)?;
    let active = m.plain_read32(s + 0x9194)?.to_le_bytes();
    for (i, &index) in active[..3].iter().enumerate() {
        if let Some(member) = unit(m, s, index) {
            members.push((i + 1, member))
        }
    }
    Some(members)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Apps {
    pub points: u32,
    pub rows: Vec<App>,
    pub confirm: Option<(Vec<String>, usize)>,
    pub row: usize,
    pub start: u32,
    pub count: u32,
    pub help: [String; 2],
    pub sort: Option<usize>,
    pub mode: u32,
    /// Whether the speech box on the upper screen is open, without its own
    /// way in and out.
    pub speaking: bool,
    /// Whether it carries the tag that points to the lower screen.
    pub tagged: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct App {
    pub name: String,
    pub icon: u16,
    pub cost: u16,
    pub owned: bool,
}
pub fn apps(m: &Memory) -> Option<View> {
    let u = ptr(m, 0x43dc88)?;
    let mode = m.plain_read32(u + 8)?;
    // At 0 the list is there and begins to come in.
    if !matches!(mode, 0 | 3..=7) {
        return None;
    }
    let root = ptr(m, 0x43da2c)?;
    let row = m.plain_read32(u + 0x30)?;
    let start = m.plain_read32(u + 0x34)?;
    let count = m.plain_read32(u + 0x2a8)?;
    if count > 141 || row >= 10 || start >= count || start + row >= count {
        return None;
    }
    let sort = if mode == 6 {
        let cursor = m.plain_read32(ptr(m, 0x43dd24)? + 0x7a8)?;
        if cursor >= 4 {
            return None;
        }
        Some(cursor as usize)
    } else {
        None
    };
    let state = ptr(m, 0x43e2ac)?;
    let points = m.plain_read32(state + 0x9870)?;
    let (base, len) = table(m, 11, 0, 64)?;
    let mut rows = Vec::new();
    for i in start..count.min(start + 10) {
        let id = m.plain_read32(u + 0x74 + i * 4)?;
        if id > 140 {
            return None;
        }
        let record = (0..len.min(141))
            .map(|n| base + n * 64)
            .find(|&at| half(m, at + 32) == Some(id as u16))?;
        let cost = half(m, record + 38)?;
        let name = string(m, record, 32)?;
        let owned = byte(m, state + 0x981e + id / 8)? & (1 << (id % 8)) != 0;
        rows.push(App {
            name,
            owned,
            cost,
            icon: 41 + u16::from(byte(m, record + 0x23)?),
        });
    }
    // The confirmation text can wait for Next even with both answers
    // preloaded. Only an active guest cursor owns the dialog.
    let confirm = if mode == 4 {
        match crate::game::choices(m) {
            Some(View::Choice { rows, row, .. }) => Some((rows, row)),
            _ => None,
        }
    } else {
        None
    };
    let help = if mode == 0 {
        Default::default() // It still has that of the menu.
    } else {
        [string(m, root + 0x4d0, 64)?, string(m, root + 0x510, 64)?]
    };
    let speech = crate::game::speech(m).filter(|_| matches!(mode, 4 | 7));
    let [open, over] = speech.unwrap_or_default();
    Some(View::Apps(Apps {
        confirm,
        points,
        rows,
        row: row as usize,
        start,
        count,
        help,
        sort,
        mode,
        speaking: open,
        tagged: mode == 4 && over,
    }))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lesson {
    pub teacher: String,
    pub pupil: String,
    pub offered: Vec<crate::battle::Entry>,
    pub staged: Vec<crate::battle::Entry>,
    pub source: usize,
    pub dest: usize,
    pub stage: u32,
    pub phase: u32,
    pub keys: Vec<crate::game::Action>,
    pub answers: Option<(Vec<String>, usize)>,
    pub help: [String; 2],
    pub future: Vec<Option<u16>>,
    pub learning: bool,
    pub capacity: usize,
    /// Left-side slot masks, separate from the skill IDs.
    pub changed: u8,
    pub boosted: u8,
    /// Right-side rows unavailable for transfer. Still inspectable.
    pub blocked: u8,
}

/// What a whisper is at while the first one of a game is explained. USA keeps
/// the bit once that has been seen.
pub const INSTRUCTIONS: u32 = 20;
fn instructed(m: &Memory, s: u32) -> Option<bool> {
    Some(m.plain_read32(s + 0xba24)? & 1 << 6 != 0)
}

impl Lesson {
    pub fn inspectable(&self) -> bool {
        self.stage == 13 && self.phase == 4 && self.answers.is_none()
    }
}
pub(crate) fn moves(m: &Memory, addr: u32, count: u32) -> Option<Vec<crate::battle::Entry>> {
    priced_moves(
        m,
        addr,
        count,
        crate::battle::DemonCost::read(m, ptr(m, 0x43e2ac)?)?,
    )
}
fn priced_moves(
    m: &Memory,
    addr: u32,
    count: u32,
    demon: crate::battle::DemonCost,
) -> Option<Vec<crate::battle::Entry>> {
    use crate::battle::{skill, Entry};
    if !(1..=8).contains(&count) {
        return None;
    }
    (0..count)
        .map(|i| {
            let id = u32::from(half(m, addr + 2 * i)?);
            if matches!(id, 0 | 65535) {
                return Some(Entry {
                    rank: 0,
                    name: "---".into(),
                    icon: None,
                    detail: String::new(),
                    id: None,
                });
            }
            let (name, base) = skill(m, id)?;
            let cost = crate::battle::script_mp(id, demon.apply(base));
            Some(Entry {
                rank: 0,
                name,
                icon: crate::battle::skill_icon(m, id),
                detail: format!("{cost} MP"),
                id: Some(id),
            })
        })
        .collect()
}

// USA 0x1cf008 calls 0x26a9fc before accepting a source. This
// restriction is separate from duplicate detection and the MP cost.
fn can_whisper(m: &Memory, id: u32) -> Option<bool> {
    let (section, stride, index, bit) = match id {
        1..=400 => (0, 104, id - 1, 31),
        401..=500 => (1, 60, id - 401, 30),
        _ => return None,
    };
    let (base, count) = table(m, 4, section, stride)?;
    if index >= count {
        return None;
    }
    let record = base + stride * index;
    if u32::from(half(m, record + 32)?) != id {
        return None;
    }
    Some(m.plain_read32(record + 56)? & (1 << bit) == 0)
}

fn lesson_marks(
    offered: &[crate::battle::Entry],
    staged: &[crate::battle::Entry],
    saved: impl Fn(usize) -> Option<u16>,
    boost: impl Fn(usize) -> Option<u16>,
) -> Option<(u8, u8, u8)> {
    let (mut changed, mut boosted, mut blocked) = (0, 0, 0);
    for (i, entry) in staged.iter().enumerate() {
        let Some(id) = entry.id else { continue };
        if id != u32::from(saved(i)?) {
            changed |= 1 << i;
        } else if boost(i)? != 0 {
            boosted |= 1 << i;
        }
        for (j, other) in offered.iter().enumerate() {
            if other.id == Some(id) {
                blocked |= 1 << j;
            }
        }
    }
    Some((changed, boosted, blocked))
}

/// The name of the demon whose level went up, and how many skills it can have.
pub(crate) fn learner(m: &Memory, l: u32) -> Option<(String, usize)> {
    let stock = byte(m, reward(m, l)?)?;
    if stock >= 24 {
        return None;
    }
    let s = ptr(m, 0x43e2ac)?;
    let id = u32::from(half(m, s + 0x604 * u32::from(stock) + 0x162)?);
    let (names, n) = table(m, 1, 1, 32)?;
    if id == 0 || id >= n {
        return None;
    }
    let capacity = 4 + (byte(m, s + 0x982d)? & 0x78).count_ones() as usize;
    Some((string(m, names + id * 32, 32)?, capacity))
}

pub fn lesson(m: &Memory) -> Option<View> {
    let l = ptr(m, 0x44dc20)?;
    let stage = m.plain_read32(l + 0x352c)?;
    let phase = m.plain_read32(l + 0x3534)?;
    if !matches!((stage, phase), (11, 0..=3 | 10) | (13, 0..=4) | (14, 0..=2 | 6) | (17, 0..=5 | 10 | 20 | 99..=101))
    {
        return None;
    }
    let stock = byte(m, reward(m, l)?)?;
    if stock >= 24 {
        return None;
    }
    let s = ptr(m, 0x43e2ac)?;
    let p = s + 0x604 * u32::from(stock);
    let id = u32::from(half(m, p + 0x162)?);
    let (teacher, capacity) = learner(m, l)?;
    let pupil = Hero::read(m)?.name;
    let mut future = Vec::new();
    let mut learning = false;
    let mut pending = false;
    let mut marks = (0, 0, 0);
    let (offered, mut staged, source, dest) = if stage != 17 {
        let h = ptr(m, 0x44e190)?;
        if byte(m, h + 0x3fc)? != 1 || u32::from(half(m, h + 0x47e)?) != id {
            return None;
        }
        let offered = moves(m, h + 0x482, m.plain_read32(h + 0x4f0)?)?;
        // The new skill is already in the visible list before the future
        // list drops it. Never disclose its name from a question mark.
        // The question mark lights up before H publishes the new row.
        // While it travels, the old cursor is still valid but has no help.
        if matches!(stage, 13 | 14) {
            let next = u32::from(half(m, h + 0x4b2)?);
            pending = (1..=500).contains(&next) && !offered.iter().any(|e| e.id == Some(next));
            learning =
                matches!(m.plain_read32(h + 0x400)?, 4 | 5) && m.plain_read32(h + 0x534)? != 0;
        }
        for i in 0..8 {
            let next = u32::from(half(m, h + 0x4a2 + 2 * i)?);
            if !(1..=500).contains(&next) {
                break;
            }
            if !offered.iter().any(|e| e.id == Some(next)) {
                future.push(crate::battle::skill_icon(m, next));
            }
        }
        (offered, Vec::new(), m.plain_read32(h + 0x4f4)? as usize, 0)
    } else if matches!(phase, 0 | 1 | INSTRUCTIONS) {
        // The tutorial draws both columns before either cursor exists.
        // USA 0x29ad98 counts Flynn's app flags 119..122.
        let open = 4 + ((half(m, s + 0x982c)? >> 7) & 15).count_ones();
        let mut count = 0;
        while count < 8 && matches!(half(m, p + 0x150 + 2 * count)?, 1..=500) {
            count += 1;
        }
        (
            moves(m, p + 0x150, count)?,
            priced_moves(m, s + 0xc4, open, Default::default())?,
            0,
            0,
        )
    } else {
        // The tentative destination (W+e8) can differ from the staged list.
        // W+d8 has one halfword per slot and reports automatic rank gains.
        let w = l + 0xd04c;
        let offered = moves(m, p + 0x150, m.plain_read32(w + 0x74)?)?;
        let staged = priced_moves(m, w + 0xc8, m.plain_read32(w + 0x10)?, Default::default())?;
        marks = lesson_marks(
            &offered,
            &staged,
            |i| half(m, s + 0xc4 + 2 * i as u32),
            |i| half(m, w + 0xd8 + 2 * i as u32),
        )?;
        (
            offered,
            staged,
            m.plain_read32(w + 0x84)? as usize,
            m.plain_read32(w + 0x20)? as usize,
        )
    };
    for (i, entry) in staged.iter_mut().enumerate() {
        if let Some(id) = entry.id {
            entry.rank = crate::battle::hero_rank(m, s, id).saturating_add((marks.1 >> i) & 1);
            if entry.rank != 0 {
                let (_, base) = crate::battle::skill(m, id)?;
                let cost = crate::battle::ranked_mp(m, id, base, entry.rank)?;
                entry.detail = format!("{cost} MP");
            }
        }
    }
    if source >= offered.len() || (!staged.is_empty() && dest >= staged.len()) {
        return None;
    }
    if stage == 17 {
        for (i, entry) in offered.iter().enumerate() {
            if !entry.id.and_then(|id| can_whisper(m, id)).unwrap_or(false) {
                marks.2 |= 1 << i;
            }
        }
    }
    // The strip with those after a whisper takes its time to come in.
    let answers = if stage == 17 {
        crate::game::sliding_choices(m)
    } else {
        crate::game::choices(m)
    };
    let answers = match answers {
        Some(View::Choice { rows, row, .. }) => Some((rows, row)),
        _ => None,
    };
    let keys = match crate::game::read_actions(m, true) {
        Some(View::ResultNext) => vec![crate::game::Action(
            zakuro_core::services::hid::PadState::A,
            "Next",
        )],
        Some(View::Actions(keys)) => keys,
        _ => Vec::new(),
    };
    // The lists would show for a moment before they are explained.
    let (phase, keys) = if stage == 17 && phase <= 1 && !instructed(m, s)? {
        (INSTRUCTIONS, Vec::new())
    } else {
        (phase, keys)
    };
    let focus = match (stage, phase) {
        (13 | 14, _) if pending => None,
        (17, 3) => staged[dest].id,
        (17, 2 | 10) | (11 | 13 | 14, _) => offered[source].id,
        _ => None,
    };
    let text = focus
        .and_then(|id| crate::battle::skill_help(m, id))
        .unwrap_or_default();
    let mut lines = text.lines();
    let help = std::array::from_fn(|_| lines.next().unwrap_or_default().to_owned());
    Some(View::Lesson(Lesson {
        teacher,
        pupil,
        offered,
        staged,
        source,
        dest,
        stage,
        phase,
        keys,
        answers,
        help,
        future,
        learning,
        capacity,
        changed: marks.0,
        boosted: marks.1,
        blocked: marks.2,
    }))
}

#[cfg(test)]
mod lesson_tests {
    use super::*;
    use crate::battle::Entry;
    fn entries(ids: &[u32]) -> Vec<Entry> {
        ids.iter()
            .map(|id| Entry {
                rank: 0,
                name: String::new(),
                icon: None,
                detail: String::new(),
                id: (*id != 0).then_some(*id),
            })
            .collect()
    }
    #[test]
    fn rank_gain_and_new_slot_are_independent() {
        let offered = entries(&[1, 81]);
        let saved = [10, 28, 19, 81, 0];
        let check = |ids| {
            lesson_marks(
                &offered,
                &entries(ids),
                |i| Some(saved[i]),
                |i| Some(u16::from(i == 3)),
            )
        };
        assert_eq!(check(&[10, 28, 19, 81, 0]), Some((0, 8, 2)));
        assert_eq!(check(&[10, 28, 19, 1, 0]), Some((8, 0, 1)));
        assert_eq!(check(&[10, 28, 19, 81, 1]), Some((16, 8, 3)));
    }
}
