//! IV USA fusion controller. Only expose a recipe list while its own mode is current.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub parents: [u16; 2],
    pub result: u16,
}
impl Recipe {
    fn read(raw: u64) -> Option<Self> {
        let [a, b, result] = [0, 15, 34].map(|k| ((raw >> k) & 0x3ffu64) as u16);
        if [a, b, result].contains(&0) {
            return None;
        }
        Some(Self {
            parents: [a, b],
            result,
        })
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fusion {
    Recommended(Vec<Recipe>),
    Conditions {
        row: usize,
        child: Option<(usize, usize)>,
        ways: usize,
    },
    Result {
        species: u16,
        ways: usize,
    },
    Pairs {
        options: Vec<Recipe>,
        row: usize,
        sort: bool,
    },
    Lesson {
        recipe: Recipe,
        source: Vec<u16>,
        row: usize,
        staged: Vec<u16>,
        confirm: bool,
    },
}
impl Fusion {
    // Caller supplies F=[0x43dd68] and |a| m.plain_read32(a).
    pub fn read(f: u32, word: impl Fn(u32) -> Option<u32>) -> Option<Self> {
        if f == 0 || f & 3 != 0 {
            return None;
        }
        let w = |i: u32| word(f.checked_add(i)?);
        let h = |i: u32| Some((w(i & !3)? >> ((i & 2) * 8)) as u16);
        let raw = |i: u32| Some(u64::from(w(i)?) | (u64::from(w(i + 4)?) << 32));
        // Transition mode still paints the outgoing page until the next phase starts.
        let phase = match w(0x400)? {
            33 => w(0x408)?,
            p => p,
        };
        let cursor = |at: u32, limit: u32| {
            if !matches!(w(at)?, 6 | 7) {
                return None;
            }
            let count = w(at + 16)?;
            let index = w(at + 32)?.checked_add(w(at + 36)?)?;
            (index < count && count <= limit).then_some((index as usize, count as usize))
        };
        let pair = |row: usize| {
            let i = u32::from(h(0x6ce2 + 2 * row as u32)?);
            if i >= 2500 {
                return None;
            }
            let r = Recipe::read(raw(0x1390 + 8 * i)?)?;
            (r.result == h(0x6660)?).then_some(r)
        };
        Some(match phase {
            2 => Self::Recommended(
                (0..3)
                    .filter_map(|i| Recipe::read(raw(0x9438 + 8 * i)?))
                    .collect(),
            ),
            5 | 6 => {
                let row = w(0x508)? as usize;
                if row >= w(0x4f8)? as usize {
                    return None;
                }
                let child = if phase == 6 {
                    Some(cursor(0x54c, 128)?)
                } else {
                    None
                };
                Self::Conditions {
                    row,
                    child,
                    ways: w(0x5b4)? as usize,
                }
            }
            11 => {
                let species = h(0x6660)?;
                if species == 0 {
                    return None;
                }
                Self::Result {
                    species,
                    ways: w(0x5b4)? as usize,
                }
            }
            13 | 14 => {
                let (row, count) = cursor(0x6c7c, 1500)?;
                if count != w(0x789c)? as usize {
                    return None;
                }
                Self::Pairs {
                    options: (0..count).map(pair).collect::<Option<_>>()?,
                    row,
                    sort: phase == 14,
                }
            }
            15 | 16 | 19 => {
                let (selected, _) = cursor(0x6c7c, 1500)?;
                let (row, n) = cursor(0x9204, 96)?;
                let learned = w(0x926c)? as usize;
                if learned > 8 {
                    return None;
                }
                let skills = |at: u32, count: usize| {
                    (0..count)
                        .map(|i| h(at + 2 * i as u32).filter(|s| (1..=500).contains(s)))
                        .collect::<Option<Vec<_>>>()
                };
                Self::Lesson {
                    recipe: pair(selected)?,
                    source: skills(0x9020, n)?,
                    row,
                    staged: skills(0x9010, learned)?,
                    confirm: phase == 19,
                }
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hold_the_recipe_until_the_incoming_sheet_is_ready() {
        let encoded = 109u64 | (474u64 << 15) | (78u64 << 34);
        let read = |phase| {
            Fusion::read(0x1000, |addr| {
                Some(match addr - 0x1000 {
                    0x400 => phase,
                    0x408 => 13,
                    0x6c7c => 7,
                    0x6c8c | 0x789c => 1,
                    0x6ce0 => 2 << 16,
                    0x13a0 => encoded as u32,
                    0x13a4 => (encoded >> 32) as u32,
                    0x6660 => 78,
                    _ => 0,
                })
            })
        };
        assert_eq!(
            read(13),
            Some(Fusion::Pairs {
                options: vec![Recipe {
                    parents: [109, 474],
                    result: 78
                }],
                row: 0,
                sort: false
            })
        );
        assert_eq!(read(33), read(13));
        assert_eq!(read(0), None);
    }
}
