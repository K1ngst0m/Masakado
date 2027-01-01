//! IV USA fusion controller. Only expose a recipe list while its own mode is current.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub parents: [u16; 2],
    pub from_book: [bool; 2],
    pub result: u16,
}
impl Recipe {
    pub(crate) fn read(raw: u64) -> Option<Self> {
        let [a, b, result] = [0, 15, 34].map(|k| ((raw >> k) & 0x3ffu64) as u16);
        if [a, b, result].contains(&0) {
            return None;
        }
        Some(Self {
            parents: [a, b],
            // 0x29e990 charges only sources whose two-bit type is 3.
            from_book: [30, 32].map(|k| (raw >> k) & 3u64 == 3),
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
    },
    Result {
        species: Vec<u16>,
        row: usize,
        sort: bool,
    },
    Pairs {
        options: Vec<Recipe>,
        row: usize,
        sort: bool,
    },
    Lesson {
        result: u16,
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
            // +16 is the visible extent. +28 includes rows outside the viewport.
            let count = w(at + 28)?;
            let index = w(at + 32)?.checked_add(w(at + 36)?)?;
            (index < count && count <= limit).then_some((index as usize, count as usize))
        };
        // 0x6660 is pre-sort order. Both layouts publish the ordered IDs
        // here and retain the selected result throughout pair selection.
        let selection = || {
            let count = w(0x6264)?;
            let row = w(0x625c)?.checked_add(w(0x6260)?)?;
            (row < count && count <= 500).then_some((row, count))
        };
        let result = |i| h(0x6278 + 2 * i).filter(|&id| id != 0);
        let pair = |row: usize| {
            let i = u32::from(h(0x6ce2 + 2 * row as u32)?);
            if i >= 2500 {
                return None;
            }
            let r = Recipe::read(raw(0x1390 + 8 * i)?)?;
            (r.result == result(selection()?.0)?).then_some(r)
        };
        Some(match phase {
            2 => Self::Recommended(
                (0..3)
                    .filter_map(|i| Recipe::read(raw(0x9438 + 8 * i)?))
                    .collect(),
            ),
            // The condition cursor already contains the expanded rows
            // during the eight ticks of the disclosure animation.
            5 | 6 | 9 => {
                let row = w(0x508)? as usize;
                if row >= w(0x4f8)? as usize {
                    return None;
                }
                let child = if phase == 6 {
                    Some(cursor(0x54c, 501)?)
                } else {
                    None
                };
                Self::Conditions { row, child }
            }
            11 | 12 => {
                let (row, count) = selection()?;
                Self::Result {
                    species: (0..count).map(result).collect::<Option<_>>()?,
                    row: row as usize,
                    sort: phase == 12,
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
            // 16 hands a skill down, 17 takes it back, and 18 the last one.
            15..=19 => {
                // Special fusion bypasses the pair grid. The normal cursor and
                // its count can both survive the switch to a special recipe.
                let result = if w(0x420)? == 1 {
                    let n = w(0x928c)?;
                    let row = w(0x9290)?.checked_add(w(0x9294)?)?;
                    if n > 68 || row >= n || w(0x6670)? != n {
                        return None;
                    }
                    let id = result(row)?;
                    if id != h(0x5210)? {
                        return None;
                    }
                    id
                } else {
                    pair(cursor(0x6c7c, 1500)?.0)?.result
                };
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
                    result,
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
    fn expanded_cursor_is_already_published_during_disclosure() {
        let read = |phase| {
            Fusion::read(0x1000, |addr| {
                Some(match addr - 0x1000 {
                    0x400 => phase,
                    0x4f8 => 8,
                    0x508 => 5,
                    _ => 0,
                })
            })
        };
        assert_eq!(
            read(9),
            Some(Fusion::Conditions {
                row: 5,
                child: None
            })
        );
        assert_eq!(read(9), read(5));
    }
    #[test]
    fn hold_the_recipe_until_the_incoming_sheet_is_ready() {
        let encoded = 109u64 | (474u64 << 15) | (78u64 << 34);
        let read = |phase| {
            Fusion::read(0x1000, |addr| {
                Some(match addr - 0x1000 {
                    0x400 => phase,
                    0x408 => 13,
                    0x6c7c => 7,
                    0x6c98 | 0x789c | 0x6264 => 1,
                    0x6ce0 => 2 << 16,
                    0x13a0 => encoded as u32,
                    0x13a4 => (encoded >> 32) as u32,
                    0x6278 => 78,
                    _ => 0,
                })
            })
        };
        assert_eq!(
            read(13),
            Some(Fusion::Pairs {
                options: vec![Recipe {
                    parents: [109, 474],
                    from_book: [false; 2],
                    result: 78
                }],
                row: 0,
                sort: false
            })
        );
        assert_eq!(read(33), read(13));
        assert_eq!(read(0), None);
    }

    #[test]
    fn sorted_result_selects_its_own_parents() {
        let recipe = 78u64 | (249u64 << 15) | (109u64 << 34);
        let read = |phase, target: u32| {
            Fusion::read(0x1000, |a| {
                Some(match a - 0x1000 {
                    0x400 => phase,
                    0x6264 => 3,
                    0x625c => 1,
                    0x6278 => 78 | (target << 16),
                    0x627c => 92,
                    0x6660 => 78 | (92 << 16),
                    0x6c7c => 7,
                    0x6c98 | 0x789c => 1,
                    0x1390 => recipe as u32,
                    0x1394 => (recipe >> 32) as u32,
                    _ => 0,
                })
            })
        };
        assert_eq!(
            read(11, 109),
            Some(Fusion::Result {
                species: vec![78, 109, 92],
                row: 1,
                sort: false
            })
        );
        assert!(matches!(read(13, 109), Some(Fusion::Pairs { .. })));
        assert_eq!(read(13, 92), None);
    }
    #[test]
    fn dropdown_wrap_uses_scroll_offset() {
        let current = Fusion::read(0x1000, |a| {
            Some(match a - 0x1000 {
                0x400 => 6,
                0x4f8 | 0x55c => 8,
                0x508 => 6,
                0x54c => 7,
                0x568 => 21,
                0x56c => 7,
                0x570 => 13,
                _ => 0,
            })
        });
        assert_eq!(
            current,
            Some(Fusion::Conditions {
                row: 6,
                child: Some((20, 21))
            })
        );
    }

    #[test]
    fn special_inheritance_follows_the_active_recipe_and_staged_slots() {
        let read = |phase, staged, expected| {
            Fusion::read(0x1000, |a| {
                Some(match a - 0x1000 {
                    0x400 => phase,
                    0x420 | 0x6264 | 0x9290 => 1,
                    0x6670 | 0x928c => 10,
                    0x9294 => 4,
                    0x6278 => 40,
                    0x6280 => 242 | (331 << 16),
                    0x5210 => expected,
                    0x9204 => 7,
                    0x9220 => 2,
                    0x9020 => 16 | (115 << 16),
                    0x926c => staged,
                    0x9010 => 16,
                    _ => 0,
                })
            })
        };
        for phase in 15..=19 {
            for count in [0, 1] {
                assert_eq!(
                    read(phase, count, 331),
                    Some(Fusion::Lesson {
                        result: 331,
                        source: vec![16, 115],
                        row: 0,
                        staged: vec![16; count as usize],
                        confirm: phase == 19,
                    })
                );
            }
            assert_eq!(read(phase, 1, 40), None);
        }
    }
    #[test]
    fn book_sources_are_independent() {
        for (raw, expected) in [
            (0x13b407c806du64, [false, true]),
            (0x13bc0ed00f9, [true, true]),
            (0x139407c806d, [false, false]),
        ] {
            assert_eq!(Recipe::read(raw).unwrap().from_book, expected)
        }
    }
}
