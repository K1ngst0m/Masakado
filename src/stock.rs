//! IV USA party/stock cursor adapter for Camp and battle.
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
    /// Visible cells of the locked Fusion Lite parents, excluding duplicate stock cards.
    pub materials: u32,
    pub compact: bool,
    pub capacity: usize,
    pub party: [Option<u8>; 3],
    pub order: Vec<Option<u8>>,
    pub selected: Option<Cell>,
    /// Guest eligibility follows the on-screen stock permutation. It does not
    /// follow the saved index or the cursor, which may stay on a full unit.
    pub recipients: Option<u32>,
    // The guest keeps the inactive band lit while only the opposite band
    // accepts a destination. A deployed duplicate can itself be a valid return.
    pub(crate) dimmed: u32,
    pub source: Option<Cell>,
    pub sort: Option<usize>,
    pub phase: u32,
}
#[derive(Clone, Copy, PartialEq)]
enum Owner {
    Camp(u32),
    Swap,
    Revive,
    Fusion,
}

impl Stock {
    pub fn deployed(&self, cell: Cell) -> bool {
        matches!(cell, Cell::Stock(i) if self.order.get(i).is_some_and(|id| id.is_some() && self.party.contains(id)))
    }

    /// A group cast has no movable cursor. Its mask stays on the affected
    /// cards during recovery, then refreshes even if the page stays open.
    pub fn group_target(&self, cell: Cell) -> bool {
        matches!(self.phase, 10 | 20)
            && !self.deployed(cell)
            && self
                .recipients
                .is_some_and(|mask| mask & (1 << cell.index()) != 0)
    }

    /// g is [43dcf0], s is [43e2ac], sort is [43dd24] if present.
    /// Camp modes 6, 24, 42 decimal respectively own the preview, summon and sort.
    pub fn read(
        g: u32,
        s: u32,
        sort: Option<u32>,
        camp: u32,
        read: impl Fn(u32) -> Option<u32>,
    ) -> Option<Self> {
        Self::read_grid(g, s, sort, Owner::Camp(camp), read)
    }

    pub(crate) fn battle(
        mode: u32,
        g: u32,
        s: u32,
        sort: Option<u32>,
        read: impl Fn(u32) -> Option<u32>,
    ) -> Option<Self> {
        let owner = match (mode, read(g.checked_add(0x66c)?)?) {
            (26, 2 | 3) => Owner::Swap,
            (27, 10 | 11) => Owner::Fusion,
            (20, 5) | (21, 8) => Owner::Revive,
            _ => return None,
        };
        Self::read_grid(g, s, sort, owner, read)
    }

    fn read_grid(
        g: u32,
        s: u32,
        sort: Option<u32>,
        owner: Owner,
        read: impl Fn(u32) -> Option<u32>,
    ) -> Option<Self> {
        let swap = owner == Owner::Swap;
        let camp = match owner {
            Owner::Camp(mode) => mode,
            _ => 0,
        };
        if g == 0 || s == 0 {
            return None;
        }
        let get = |off: u32| read(g.checked_add(off)?);
        let phase = get(0x1c)?;
        let modal = phase == 15;
        match (camp, phase) {
            (_, 0 | 4 | 6 | 8 | 15 | 21) if swap => (),
            (_, 0 | 3 | 8 | 11 | 14 | 15 | 21) if owner == Owner::Fusion => (),
            (_, 0 | 8 | 15 | 21) if owner == Owner::Revive => (),
            (6, 0 | 1)
            | (11 | 15, 8 | 10 | 19 | 20)
            | (15, 15) // Sort opened while selecting a field skill recipient
            | (20, 0 | 8 | 15 | 21)
            | (24, 0 | 8 | 4 | 6 | 15 | 21)
            | (25, 0 | 8 | 15 | 18 | 21)
            | (42, 15) => (),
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
        let indices = read(s.checked_add(0x9194)?)?.to_le_bytes();
        // G+518 is an animation clock, even in the Camp preview. Both
        // zoom directions reset it to 0 and count up to 8. S+9197 owns
        // the unlocked stock capacity independently of the visible count.
        let capacity = usize::from(indices[3]);
        let n = get(0x28)? as usize;
        if capacity == 0 || capacity > 24 || n > capacity {
            return None;
        }
        let mut party = [None; 3];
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
            // Full-size cards page horizontally after three rows. The
            // compact grid already includes every row and can retain the
            // previous full-size page number. Order and masks are absolute.
            let local = (r - usize::from(has_party)) * 4 + col;
            let index = if !compact && capacity > 12 {
                if local >= 12 {
                    return None;
                }
                match get(0x2c)? {
                    0 => local,
                    1 => local + 12,
                    _ => return None,
                }
            } else {
                local
            };
            (index < capacity).then_some(Cell::Stock(index))
        };
        // In battle a demon begins with its party slot already committed.
        // After sorting, the prior cursor and the committed source may differ.
        let stage = if (swap || camp == 24) && modal {
            get(0x24)?
        } else {
            phase
        };
        let parent = || {
            let (active, other) = if compact {
                (0xa6c, 0xa08)
            } else {
                (0xa08, 0xa6c)
            };
            // On a row change the current layout publishes its destination
            // in state 6. The other can still be in 7 after a zoom, with a
            // stale cursor. Use it only to distinguish entry from movement.
            if matches!(owner, Owner::Camp(k) if k != 25) {
                match get(active)? {
                    7 => (),
                    6 if get(other) == Some(7) => (),
                    _ => return None,
                }
            }
            grid(active, true)
        };
        let (selected, source) = match stage {
            18 if camp == 25 => {
                let party = get(0x670)? as usize;
                let stored = get(0x674)? as usize;
                let cell = if (1..4).contains(&party) {
                    Cell::Party(party)
                } else {
                    order.get(stored)?.as_ref()?;
                    Cell::Stock(stored)
                };
                (Some(cell), None)
            }
            8 if camp == 20 => (parent(), None),
            8 => (Some(parent()?), None),
            19 => (parent(), None),
            6 => {
                let i = get(0x670)? as usize;
                if !(1..4).contains(&i) {
                    return None;
                }
                (
                    Some(grid(if compact { 0x9a4 } else { 0x940 }, false)?),
                    Some(Cell::Party(i)),
                )
            }
            4 => {
                let col = get(0x924)? as usize;
                if col >= 4 {
                    return None;
                }
                let i = get(0x674)? as usize;
                order.get(i)?.as_ref()?;
                (Some(Cell::Party(col)), Some(Cell::Stock(i)))
            }
            _ => (None, None),
        };
        let mut dimmed = 0;
        let recipients = if matches!(camp, 11 | 15 | 24 | 25) || !matches!(owner, Owner::Camp(_)) {
            let mut mask = 0;
            for (i, value) in get(0x678)?.to_le_bytes().iter().enumerate() {
                if *value != 0 {
                    mask |= 1 << i;
                }
            }
            for (i, id) in order.iter().enumerate() {
                if id.is_some() && get(0x73c + 8 * i as u32)? & 0xffff != 0 {
                    mask |= 1 << (4 + i);
                }
            }
            dimmed = !mask;
            Some(if swap || camp == 24 {
                // Exclude the inactive half of the grid, even when the
                // corresponding eligibility bytes still contain ones.
                match phase {
                    4 => mask & 0xe,
                    6 => mask & !0xf,
                    8 => mask & !1,
                    _ => 0,
                }
            } else {
                mask
            })
        } else {
            // Camp shades the deployed copies in its preview. In Status
            // each of them is a selectable route to the same character.
            if matches!(camp, 6 | 42) {
                for (i, id) in order.iter().enumerate() {
                    if id.is_some() && party.contains(id) {
                        dimmed |= 1 << (i + 4);
                    }
                }
            }
            None
        };
        Some(Self {
            materials: 0,
            dimmed,
            recipients,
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
#[cfg(test)]
mod tests {
    use super::*;
    fn swap_grid(phase: u32, compact: bool) -> Stock {
        Stock::battle(26, 0x100, 0x1000, None, |p| {
            if p == 0xa194 {
                return Some(0x080201ff);
            }
            Some(match p - 0x100 {
                0x1c => phase,
                0x28 => 3,
                0x40 => u32::from(compact) << 16,
                0x518 => 1 << 16,
                0x66c => 2,
                0x670 => 1,
                0x674 => 0,
                0x678 => 0x01010100,
                0x738 => 3,
                0x73c => 1,
                0x740 => 1,
                0x748 => 2,
                0x750..=0x770 => u32::MAX,
                0x924 => 2,
                0x988 => 1,
                0x9ec => 3,
                0xa28 => 1,
                0xa50 => 1,
                0xab4 => 1,
                _ => 0,
            })
        })
        .unwrap()
    }

    #[test]
    fn revival_follows_the_display_order_after_a_ko_and_cannot_be_mistaken_for_swap() {
        // Balor: the empty third party cell used to contain stock ID 1,
        // now the first selectable reserve ahead of the deployed copies.
        for compact in [false, true] {
            let read = |p| {
                Some(match p {
                    0xa194 => 0x0800ff03,
                    _ => match p - 0x100 {
                        0x1c | 0x66c => 8,
                        0x28 => 5,
                        0x40 => u32::from(compact) << 16,
                        0x738 | 0x73c | 0xa28 | 0xa8c => 1,
                        0x740 => 3,
                        0x748 => 0,
                        0x750 => 4,
                        0x758 => 2,
                        0x760 | 0x768 | 0x770 => u32::MAX,
                        _ => 0,
                    },
                })
            };
            let g = Stock::battle(21, 0x100, 0x1000, None, read).unwrap();
            assert_eq!(g.party, [Some(3), None, Some(0)]);
            assert_eq!(g.selected, Some(Cell::Stock(0)));
            assert_eq!(g.order[0], Some(1));
            assert_eq!(g.recipients, Some(1 << 4));
            assert_eq!(g.source, None);
            assert!(Stock::battle(26, 0x100, 0x1000, None, read).is_none());
        }
    }

    #[test]
    fn samarecarm_uses_the_fourth_reserve_and_rejects_the_old_item_grid() {
        // Sarasvati moves the cursor to Zouchouten, leaving the vacant
        // party slot and all surviving stock members unavailable.
        let read = |p| {
            Some(match p {
                0xa194 => 0x0a0508ff,
                _ => match p - 0x100 {
                    0x1c => 8,
                    0x66c => 5,
                    0x28 => 9,
                    0xa28 | 0x754 => 1,
                    0xa50 => 3,
                    k @ 0x738..=0x780 if (k - 0x738) % 8 == 0 => {
                        [8, 1, 5, 6, 7, 4, 2, 3, 0, u32::MAX][((k - 0x738) / 8) as usize]
                    }
                    _ => 0,
                },
            })
        };
        let g = Stock::battle(20, 0x100, 0x1000, None, read).unwrap();
        assert_eq!(g.selected, Some(Cell::Stock(3)));
        assert_eq!(g.order[3], Some(6));
        assert_eq!(g.recipients, Some(1 << 7));
        for mode in [21, 26] {
            assert!(Stock::battle(mode, 0x100, 0x1000, None, read).is_none());
        }
    }

    #[test]
    fn swap_allows_empty_party_but_blocks_deployed_and_blank_stock() {
        let g = swap_grid(8, true);
        assert_eq!(g.selected, Some(Cell::Party(1)));
        assert_eq!(g.party[0], None);
        assert_eq!(g.capacity, 8);
        assert_eq!(g.recipients, Some(0x1e));
        let g = swap_grid(6, false);
        assert_eq!(g.source, Some(Cell::Party(1)));
        assert_eq!(g.selected, Some(Cell::Stock(1)));
        assert_eq!(g.recipients, Some(0x10));
        assert_eq!(swap_grid(6, true).selected, Some(Cell::Stock(3)));
    }

    #[test]
    fn swap_sort_moves_source_independently_of_old_grid_cursor() {
        let g = swap_grid(4, false);
        assert_eq!(g.source, Some(Cell::Stock(0)));
        assert_eq!(g.selected, Some(Cell::Party(2)));
        assert_eq!(g.recipients, Some(0xe));
    }

    #[test]
    fn preview_and_status_keep_the_unlocked_slots_through_zoom_and_sort() {
        for (mode, phase) in [(6, 1), (20, 8), (20, 15), (42, 15), (15, 15)] {
            for tick in 0..=8 {
                let g = Stock::read(0x100, 0x1000, Some(0x3000), mode, |p| {
                    Some(match p {
                        0xa194 => 0x0cff0100,
                        0x3798 => 6,
                        0x37a8 => 1,
                        _ => match p - 0x100 {
                            0x1c => phase,
                            0x28 => 4,
                            0x40 => 1 << 16,
                            0x518 => tick << 16,
                            0x738 => 0,
                            0x740 => 2,
                            0x748 => 3,
                            0x750 => 1,
                            0x758..=0x790 => u32::MAX,
                            0xa6c => 7,
                            0xa8c => 1, // one visible row plus a two-row scroll
                            0xa90 => 2,
                            0xab4 => 3,
                            _ => 0,
                        },
                    })
                })
                .unwrap();
                assert!(g.compact);
                assert_eq!(g.capacity, 12);
                assert_eq!(g.order.len(), 12);
                assert_eq!(g.order.iter().flatten().count(), 4);
                assert_eq!(g.selected, (phase == 8).then_some(Cell::Stock(11)));
                assert_eq!(g.sort, (phase == 15).then_some(1));
            }
        }
    }

    #[test]
    fn crossing_a_partial_row_after_zoom_uses_the_current_layout() {
        for compact in [false, true] {
            let (active, other) = if compact {
                (0xa6c, 0xa08)
            } else {
                (0xa08, 0xa6c)
            };
            let cursor = |previous, row, col| {
                Stock::read(0x100, 0x1000, None, 20, |p| {
                    if p == 0xa194 {
                        return Some(0x0affffff);
                    }
                    Some(match p - 0x100 {
                        0x1c => 8,
                        0x40 => u32::from(compact) << 16,
                        0x738..=0x780 => u32::MAX,
                        a if a == active => 6,
                        a if a == active + 0x20 => row,
                        a if a == active + 0x48 => col,
                        a if a == other => previous,
                        a if a == other + 0x20 => 3,
                        _ => 0,
                    })
                })
                .unwrap()
                .selected
            };
            assert_eq!(cursor(6, 3, 1), None);
            assert_eq!(cursor(7, 3, 1), Some(Cell::Stock(9)));
            assert_eq!(cursor(7, 3, 2), None);
            assert_eq!(cursor(7, 0, 1), Some(Cell::Party(1)));
        }
    }

    #[test]
    fn second_page_and_compact_grid_select_the_same_absolute_slot() {
        for (mode, phase) in [(20, 8), (24, 8), (24, 6), (11, 8), (15, 8), (25, 8)] {
            for compact in [false, true] {
                let base = match (phase, compact) {
                    (6, false) => 0x940,
                    (6, true) => 0x9a4,
                    (_, false) => 0xa08,
                    (_, true) => 0xa6c,
                };
                let read = |page, row, col| {
                    Stock::read(0x100, 0x1000, None, mode, |p| {
                        if p == 0xa194 {
                            return Some(0x10ffff00);
                        }
                        Some(match p - 0x100 {
                            0x1c => phase,
                            0x28 => 2,
                            0x2c => page,
                            0x40 => u32::from(compact) << 16,
                            0x670 => 1,
                            0x738 => 0,
                            0x7b0 => 4,
                            0x7b4 => 1,
                            0x740..=0x7a8 => u32::MAX,
                            a if a == base => 7,
                            a if a == base + 0x20 => row,
                            a if a == base + 0x48 => col,
                            _ => 0,
                        })
                    })
                };
                let row = 3 * u32::from(compact) + u32::from(phase != 6);
                let g = read(1, row, 3).unwrap();
                assert_eq!(g.selected, Some(Cell::Stock(15)));
                assert_eq!(g.order[15], Some(4));
                assert_eq!(g.source, (phase == 6).then_some(Cell::Party(1)));
                assert_eq!(g.recipients, (mode != 20).then_some(1 << 19));
                if phase != 6 {
                    assert_eq!(read(1, 0, 3).unwrap().selected, Some(Cell::Party(3)));
                }
                if !compact {
                    assert_eq!(read(0, row, 3).unwrap().selected, Some(Cell::Stock(3)));
                    assert_eq!(read(1, row + 1, 3).and_then(|g| g.selected), None);
                }
            }
        }
    }

    fn roster(camp: u32, phase: u32, mask: u32, column: u32) -> Stock {
        Stock::read(0x100, 0x1000, None, camp, |addr| match addr {
            0xa194 => Some(0x08020100),
            _ => Some(match addr - 0x100 {
                0x1c => phase,
                0x28 => 2,
                0x518 => 8 << 16,
                0x678 => mask,
                0x738 => 1,
                0x740 => 3,
                0x744 => 1,
                0x748..=0x770 => u32::MAX,
                0xa08 => 7,
                0xa50 => column,
                _ => 0,
            }),
        })
        .unwrap()
    }
    #[test]
    fn group_recovery_keeps_the_party_and_sorted_reserves_without_a_cursor() {
        for phase in [10, 20] {
            let grid = roster(15, phase, 0x0001_0001, 3);
            assert_eq!(grid.selected, None);
            assert!(grid.group_target(Cell::Party(0)));
            assert!(grid.group_target(Cell::Party(2)));
            assert!(!grid.group_target(Cell::Party(3)));
            assert!(!grid.group_target(Cell::Stock(0)));
            assert!(grid.group_target(Cell::Stock(1)));
        }
        assert!(!roster(15, 8, 1, 0).group_target(Cell::Party(0)));
    }
    #[test]
    fn deployed_copies_are_bright_in_status_and_dim_in_preview() {
        let preview = roster(6, 1, 0, 0);
        let status = roster(20, 8, u32::MAX, 0);
        assert_eq!(preview.order, status.order);
        assert_eq!(preview.dimmed, 1 << Cell::Stock(0).index());
        assert_eq!(status.dimmed, 0);
        assert_eq!(status.recipients, None);
    }
    #[test]
    fn summon_tracks_sorted_source_and_empty_destination_in_both_layouts() {
        for compact in [false, true] {
            for phase in [4, 6, 15] {
                let g = Stock::read(0x100, 0x1000, Some(0x3000), 24, |p| {
                    Some(match p {
                        0xa194 => 0x08ff0100,
                        0x3798 => 6,
                        0x37a8 => 1,
                        _ => match p - 0x100 {
                            0x1c => phase,
                            0x24 => 4,
                            0x28 => 4,
                            0x40 => u32::from(compact) << 16,
                            0x670 => 3,
                            0x674 => 2,
                            0x678 => 0x01010100,
                            0x738 => 0,
                            0x740 => 2,
                            0x748 => 3,
                            0x744 | 0x74c => 1,
                            0x750 => 1,
                            0x758..=0x770 => u32::MAX,
                            0x924 => 3,
                            0x988 | 0x9ec => 2,
                            0xa08 => 7,
                            0xa28 => 1,
                            0xa50 => 0, // stale first column after sorting by race
                            _ => 0,
                        },
                    })
                })
                .unwrap();
                let (party, reserve) = (Some(Cell::Party(3)), Some(Cell::Stock(2)));
                assert_eq!(g.party[2], None);
                assert_eq!(g.dimmed & 255, 0x91);
                if phase == 6 {
                    assert_eq!(
                        (g.source, g.selected, g.recipients),
                        (party, reserve, Some(0x60))
                    );
                } else {
                    assert_eq!((g.source, g.selected), (reserve, party));
                    assert_eq!(g.recipients, Some(if phase == 4 { 14 } else { 0 }));
                }
            }
        }
    }

    #[test]
    fn visual_order_owns_the_recipient_mask() {
        let g = roster(15, 8, 0x01010000, 2);
        assert_eq!(g.selected, Some(Cell::Party(2)));
        assert_eq!(g.order[1], Some(3));
        assert_eq!(g.recipients, Some(0b00101100));
    }
    #[test]
    fn revival_bead_marks_only_the_fallen_reserve() {
        let g = roster(11, 8, 0, 0);
        assert_eq!(g.recipients, Some(1 << Cell::Stock(1).index()));
        assert_eq!(roster(11, 19, 0, 0).selected, Some(Cell::Party(0)));
    }
    #[test]
    fn a_healed_character_can_retain_focus() {
        for phase in [19, 8] {
            let g = roster(15, phase, 0, 3);
            assert_eq!(g.selected, Some(Cell::Party(3)));
            assert_eq!(g.recipients.unwrap() & 15, 0);
        }
    }
}
