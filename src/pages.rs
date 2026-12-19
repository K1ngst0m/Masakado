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
    pub poisoned: bool,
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
impl Hero {
    pub fn read(m: &Memory) -> Option<Self> {
        let p = ptr(m, 0x43e2ac)?;
        let name = string(m, p + 0xdc, 16)?;
        let (hp, max_hp, mp, max_mp, level) = (
            half(m, p + 0xba)?,
            half(m, p + 0xac)?,
            half(m, p + 0xbc)?,
            half(m, p + 0xae)?,
            half(m, p + 0x106)?,
        );
        if name.is_empty() || hp > max_hp || mp > max_mp || max_hp == 0 || level == 0 {
            return None;
        }
        Some(Self {
            species: 0,
            poisoned: half(m, p + 0x102)? & 0x20 != 0,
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
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub party: [u16; 4],
    pub name: String,
    pub level: u16,
    pub seconds: u32,
    pub place: String,
}
pub fn files(m: &Memory) -> Option<View> {
    let f = ptr(m, 0x44de2c)?;
    let table = ptr(m, 0x493c00)?;
    if m.plain_read32(f + 8)? != 2 || m.plain_read32(table)? != u32::from_le_bytes(*b"TBCR") {
        return None;
    }
    let saving = match m.plain_read32(f + 0x34)? {
        0 => true,
        1 => false,
        _ => return None,
    };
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
        let level = half(m, at + 0x4c)?;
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
                seconds,
                place,
            })
        });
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
    pub help: [String; 2],
    pub keys: Vec<crate::game::Action>,
    pub row: usize,
    pub left: u32,
    pub total: u32,
    pub old: [u16; 7],
    pub new: [u16; 7],
}
pub fn level(m: &Memory) -> Option<View> {
    let r = ptr(m, 0x44dc20)?;
    if m.plain_read32(r + 0x352c)? != 10 || m.plain_read32(r + 0x3654)? & 255 != 255 {
        return None;
    }
    let p = ptr(m, 0x43e2ac)?;
    let phase = m.plain_read32(r + 0x3534)?;
    // The tutorial and the final question are normal message windows.
    // Directional input edits a stat only while the editor owns the strip.
    if phase != 3 {
        return (matches!(phase, 2 | 4))
            .then(|| crate::game::read_actions(m, true))
            .flatten();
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
    let (mut old, mut new) = ([0; 7], [0; 7]);
    for i in 0..7 {
        old[i] = half(m, r + 0x366a + 2 * i as u32)?;
        new[i] = half(m, p + 0xa2 + 2 * i as u32)?;
    }
    Some(View::Level(Level {
        keys,
        help,
        row,
        left,
        total,
        old,
        new,
    }))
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
    for i in 0..175 {
        let p = 0x448e18 + i * 92;
        if m.plain_read32(p)? == map as u32 && m.plain_read32(p + 4)? == sub as u32 {
            name.push(' ');
            name.push_str(&string(m, p + 28, 64)?);
            break;
        }
    }
    Some(name)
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
        poisoned: half(m, p + 0x160)? & 0x20 != 0,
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
    if !matches!(mode, 3..=7) {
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
    let help = [string(m, root + 0x4d0, 64)?, string(m, root + 0x510, 64)?];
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
    }))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lesson {
    pub teacher: String,
    pub pupil: String,
    pub offered: Vec<String>,
    pub staged: Vec<String>,
    pub source: usize,
    pub dest: usize,
    pub phase: u32,
    pub keys: Vec<crate::game::Action>,
}
fn moves(m: &Memory, addr: u32, count: u32) -> Option<Vec<String>> {
    if !(1..=8).contains(&count) {
        return None;
    }
    (0..count)
        .map(|i| {
            let id = half(m, addr + 2 * i)?;
            if matches!(id, 0 | 65535) {
                return Some("—".to_string());
            }
            let (name, cost) = crate::battle::skill(m, id as u32)?;
            Some(format!("{name}    {cost} MP"))
        })
        .collect()
}
pub fn lesson(m: &Memory) -> Option<View> {
    let l = ptr(m, 0x44dc20)?;
    let stage = m.plain_read32(l + 0x352c)?;
    let phase = m.plain_read32(l + 0x3534)?;
    if !matches!((stage, phase), (13, 4) | (17, 2 | 3)) {
        return None;
    }
    let stock = byte(m, l + 0x3654)?;
    if stock >= 24 {
        return None;
    }
    let p = ptr(m, 0x43e2ac)? + 0x604 * stock as u32;
    let id = half(m, p + 0x162)? as u32;
    let (names, n) = table(m, 1, 1, 32)?;
    if id == 0 || id >= n {
        return None;
    }
    let teacher = string(m, names + id * 32, 32)?;
    let pupil = Hero::read(m)?.name;
    let (offered, staged, source, dest) = if stage == 13 {
        let panel = ptr(m, 0x44e190)?;
        if half(m, panel + 0x47e)? as u32 != id {
            return None;
        }
        (
            moves(m, panel + 0x482, m.plain_read32(panel + 0x4f0)?)?,
            Vec::new(),
            m.plain_read32(panel + 0x4f4)? as usize,
            0,
        )
    } else {
        // The left-hand slots are staged separately from both the proposed
        // replacement and the permanent save record until the last prompt.
        let w = l + 0xd04c;
        (
            moves(m, p + 0x150, m.plain_read32(w + 0x74)?)?,
            moves(m, w + 0xc8, m.plain_read32(w + 0x10)?)?,
            m.plain_read32(w + 0x84)? as usize,
            m.plain_read32(w + 0x20)? as usize,
        )
    };
    if source >= offered.len() || (!staged.is_empty() && dest >= staged.len()) {
        return None;
    }
    let keys = match crate::game::actions(m) {
        Some(View::ResultNext) => vec![crate::game::Action(
            zakuro_core::services::hid::PadState::A,
            "Next",
        )],
        Some(View::Actions(keys)) => keys,
        _ => Vec::new(),
    };
    Some(View::Lesson(Lesson {
        teacher,
        pupil,
        offered,
        staged,
        source,
        dest,
        phase,
        keys,
    }))
}
