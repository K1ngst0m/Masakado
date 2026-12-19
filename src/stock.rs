//! IV USA party/stock cursor adapter. Read only while the camp controller owns the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    Party(usize),
    Stock(usize),
}
impl Cell {
    pub fn index(self) -> usize {
        match self {
            Self::Party(i) => i,
            Self::Stock(i) => i + 4,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stock {
    pub compact: bool,
    pub capacity: usize,
    pub party: [Option<u8>; 3],
    pub order: Vec<Option<u8>>,
    pub selected: Option<Cell>,
    pub source: Option<Cell>,
    pub sort: Option<usize>,
    pub phase: u32,
}
impl Stock {
    /// g is [43dcf0], s is [43e2ac], sort is [43dd24] if present.
    /// Camp modes 6, 24, 42 decimal respectively own the preview, summon and sort.
    pub fn read(
        g: u32,
        s: u32,
        sort: Option<u32>,
        camp: u32,
        read: impl Fn(u32) -> Option<u32>,
    ) -> Option<Self> {
        if g == 0 || s == 0 {
            return None;
        }
        let get = |off: u32| read(g.checked_add(off)?);
        let phase = get(0x1c)?;
        let modal = phase == 15;
        match (camp, phase) {
            (6, 1) | (11 | 15 | 20, 8) | (20, 0 | 15 | 21) | (24, 8 | 4 | 6 | 15) | (42, 15) => (),
            _ => return None,
        }
        let sort = if modal {
            let z = sort?;
            if read(z.checked_add(0x798)?)? != 6 {
                return None;
            }
            let row = read(z.checked_add(0x7a8)?)?;
            if row >= 6 {
                return None;
            }
            Some(row as usize)
        } else {
            None
        };
        let compact = get(0x40)? >> 16 & 255 != 0;
        let capacity = (get(0x518)? >> 16) as usize;
        let n = get(0x28)? as usize;
        if capacity == 0 || capacity > 24 || n > capacity {
            return None;
        }
        let mut party = [None; 3];
        let indices = read(s.checked_add(0x9194)?)?.to_le_bytes();
        for (out, id) in party.iter_mut().zip(indices) {
            *out = match id {
                0..=23 => Some(id),
                255 => None,
                _ => return None,
            }
        }
        let mut order = Vec::with_capacity(capacity);
        let mut seen = 0u32;
        for i in 0..capacity {
            let id = get(0x738 + 8 * i as u32)?;
            if id == u32::MAX {
                order.push(None);
                continue;
            }
            if id >= 24 || seen & (1 << id) != 0 {
                return None;
            }
            seen |= 1 << id;
            order.push(Some(id as u8));
        }
        if seen.count_ones() as usize != n {
            return None;
        }
        let grid = |a: u32, has_party: bool| -> Option<Cell> {
            let r = get(a + 0x20)?.checked_add(get(a + 0x24)?)? as usize;
            if r > 6 {
                return None;
            }
            let col = get(a + 0x48)? as usize;
            if col >= 4 {
                return None;
            }
            if has_party && r == 0 {
                return Some(Cell::Party(col));
            }
            let index = (r - usize::from(has_party)) * 4 + col;
            (index < capacity).then_some(Cell::Stock(index))
        };
        let parent = || {
            // Both layouts can remain active mid-exchange. The source cursor stays
            // in the original layout, even after the destination changes density.
            let bases = if compact {
                [0xa6c, 0xa08]
            } else {
                [0xa08, 0xa6c]
            };
            for a in bases {
                if get(a) != Some(7) {
                    continue;
                }
                if let Some(cell) = grid(a, true) {
                    if matches!(
                        (phase, cell),
                        (8, _) | (6, Cell::Party(_)) | (4, Cell::Stock(_))
                    ) {
                        return Some(cell);
                    }
                }
            }
            None
        };
        let (selected, source) = match phase {
            8 if camp == 20 => (parent(), None),
            8 => (Some(parent()?), None),
            6 => (
                Some(grid(if compact { 0x9a4 } else { 0x940 }, false)?),
                Some(parent()?),
            ),
            4 => {
                let col = get(0x924)? as usize;
                if col >= 4 {
                    return None;
                }
                (Some(Cell::Party(col)), Some(parent()?))
            }
            _ => (None, None),
        };
        Some(Self {
            compact,
            capacity,
            party,
            order,
            selected,
            source,
            sort,
            phase,
        })
    }
}
