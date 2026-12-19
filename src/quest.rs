//! K's Tavern challenge list. Do not claim dialogue, confirmation or main-quest input.
use crate::game::{ptr, read_actions, string, Action, View};
use crate::pages::{half, table};
use zakuro_core::memory::Memory;
#[derive(Debug, Clone, PartialEq)]
pub struct QuestRow {
    pub id: u16,
    pub name: String,
    pub new: bool,
    pub taken: bool,
    pub in_progress: bool,
    pub icon: u8,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Challenges {
    pub rows: Vec<QuestRow>,
    pub row: usize,
    pub start: usize,
    pub sort: Option<usize>,
    pub help: [String; 2],
    pub keys: Vec<Action>,
}
impl Challenges {
    pub fn read(m: &Memory) -> Option<Self> {
        let q = ptr(m, 0x43dd50)?;
        let s = ptr(m, 0x43e2ac)?;
        let root = ptr(m, 0x43da2c)?;
        let sort = match m.plain_read32(q + 4)? {
            2 => None,
            30 => {
                let z = ptr(m, 0x43dd24)?;
                let n = m.plain_read32(z + 0x798)?;
                let r = m.plain_read32(z + 0x7a8)?;
                if n != 5 || r >= n {
                    return None;
                }
                Some(r as usize)
            }
            _ => return None,
        };
        if !matches!(m.plain_read32(q + 0x660)?, 6 | 7) {
            return None;
        }
        let n = m.plain_read32(q + 0x670)?;
        let row = m.plain_read32(q + 0x680)?;
        let start = m.plain_read32(q + 0x684)?;
        if !(1..=130).contains(&n) || row.checked_add(start)? >= n {
            return None;
        }
        let (base, len) = table(m, 28, 0, 436)?;
        if len > 256 {
            return None;
        }
        let taken = half(m, s + 0xc1e4)?;
        let mut rows = Vec::new();
        for i in start..n.min(start + 10) {
            let id = half(m, q + 0x78a + 2 * i)?;
            if !(101..=230).contains(&id) {
                return None;
            }
            // The US table skips IDs, starting at 138.
            let at = (0..len)
                .map(|r| base + 436 * r)
                .find(|&e| half(m, e) == Some(id))?;
            let flags = m.plain_read32(s + 0xbba4 + 4 * u32::from(id))?;
            let name = string(m, at + 8, 48)?;
            let icon = half(m, at + 6)? as u8;
            rows.push(QuestRow {
                id,
                name,
                new: flags & 0x20 != 0,
                taken: id == taken,
                in_progress: flags & 2 != 0,
                icon,
            });
        }
        if row as usize >= rows.len() {
            return None;
        }
        let Some(View::Actions(keys)) = read_actions(m, true) else {
            return None;
        };
        Some(Self {
            rows,
            row: row as usize,
            start: start as usize,
            sort,
            keys,
            help: [string(m, root + 0x4d0, 64)?, string(m, root + 0x510, 64)?],
        })
    }
}
