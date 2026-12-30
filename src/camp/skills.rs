//! Camp Skill, Have, and the sort dialog. Keep the live (move, owner)
//! pairs together. Confirm changes the guest order while Sort stays open.
use super::{
    byte, half, ptr, string, unit, Action, FieldSkill, Hero, Memory, Patients, Skills, View,
};
use zakuro_core::services::hid::PadState as Pad;

// The grid at C+1dc publishes both a visible row count (+18) and a
// total (+1c). The latter also bounds the pending cast on the next page.
pub(super) fn skill_window(read: impl Fn(u32) -> Option<u32>) -> Option<(u32, u32, u32, u32)> {
    let visible = read(0x1f4)?;
    let count = read(0x1f8)?;
    let row = read(0x1fc)?;
    let start = read(0x200)?;
    if !(1..=200).contains(&count)
        || !(1..=11).contains(&visible)
        || row >= visible
        || start.checked_add(visible)? > count
    {
        return None;
    }
    Some((start, row, visible, count))
}

pub(super) fn field_skill(m: &Memory, c: u32, s: u32, index: u32) -> Option<FieldSkill> {
    lookup(m, c, s, index, crate::battle::DemonCost::read(m, s)?)
}

fn lookup(
    m: &Memory,
    c: u32,
    s: u32,
    index: u32,
    demon: crate::battle::DemonCost,
) -> Option<FieldSkill> {
    if index >= 200 {
        return None;
    }
    let at = c + 0xe3c + index * 8;
    let id = m.plain_read32(at)?;
    let owner = match m.plain_read32(at + 4)? {
        u32::MAX => Hero::read(m)?,
        i @ 0..24 => unit(m, s, i as u8)?,
        _ => return None,
    };
    make_skill(m, s, owner, id, false, demon)
}

fn make_skill(
    m: &Memory,
    s: u32,
    owner: Hero,
    id: u32,
    preview: bool,
    demon: crate::battle::DemonCost,
) -> Option<FieldSkill> {
    let (name, base) = crate::battle::skill(m, id)?;
    let (rank, cost) = demon.rank_and_cost(m, (owner.species == 0).then_some(s), id, base)?;
    // SkillData bit 9 distinguishes field skills from combat-only
    // moves, including those with identical icons and target types.
    let field = crate::battle::active_skill_record(m, id).and_then(|at| {
        (m.plain_read32(at + 40)? & 0x200 != 0)
            .then_some((half(m, at + 54)? != 0, byte(m, at + 56)?))
    });
    Some(FieldSkill {
        preview,
        field,
        cost,
        entry: crate::battle::Entry {
            rank,
            name,
            icon: crate::battle::skill_icon(m, id),
            detail: format!("{cost} MP"),
            id: Some(id),
        },
        caster: owner,
    })
}
fn sort_cursor(count: u32, row: u32) -> Option<usize> {
    (count == Skills::SORT_LABELS.len() as u32 && row < count).then_some(row as usize)
}

// With nothing to cast the guest opens the page with a notice, and Back is
// the only key. Until then the strip still has the keys of Camp.
fn nothing_to_cast(keys: &[Action]) -> bool {
    matches!(keys, [Action(Pad::B, "Back")])
}

fn learned_row(owner: u16, species: u16, count: u32, row: u32) -> Option<usize> {
    let expected = if owner == 0 { u16::MAX } else { owner };
    (species == expected && (1..=8).contains(&count) && row < count).then_some(row as usize)
}

impl Skills {
    pub const SORT_LABELS: [&'static str; 6] = [
        "Skill Type",
        "Owner",
        "MP Cost",
        "Effect",
        "Range",
        "Alphabetic",
    ];

    pub(super) fn read(m: &Memory, c: u32, s: u32, root: u32, mode: u32) -> Option<Self> {
        let sort = if mode == 41 {
            if m.plain_read32(c + 0x24)? != 14 {
                return None;
            }
            let z = ptr(m, 0x43dd24)?;
            Some(sort_cursor(
                m.plain_read32(z + 0x798)?,
                m.plain_read32(z + 0x7a8)?,
            )?)
        } else {
            None
        };
        if mode == 14 && m.plain_read32(c + 0x1f8)? == 0 {
            let View::Actions(keys) = crate::game::read_actions(m, true)? else {
                return None;
            };
            if !nothing_to_cast(&keys) {
                return None;
            }
            return Some(Self {
                have: false,
                future: Vec::new(),
                list: Vec::new(),
                patients: Patients::default(),
                row: 0,
                start: 0,
                count: 0,
                sort: None,
                keys,
                help: String::new(),
                macca: m.plain_read32(s + 0x8c)?,
            });
        }
        let (start, row, visible, count) = skill_window(|offset| m.plain_read32(c + offset))?;
        let have = mode == 21;
        let demon = crate::battle::DemonCost::read(m, s)?;
        let mut closing = mode == 4;
        let mut future = Vec::new();
        let (list, start, row, count) = if have {
            // C retains the All cursor (potentially scrolled past row 7).
            // It identifies the owner only. H owns a separate cursor and order.
            let owner = lookup(m, c, s, start + row, demon)?.caster;
            let h = ptr(m, 0x44e190)?;
            // H clears the tab two ticks before C leaves mode 21.
            match (byte(m, h + 0x3fc)?, m.plain_read32(h + 0x400)?) {
                (1, _) => (),
                (0, 2) => closing = true,
                _ => return None,
            }
            let n = m.plain_read32(h + 0x4f0)?;
            let row = learned_row(
                owner.species,
                half(m, h + 0x47e)?,
                n,
                m.plain_read32(h + 0x4f4)?,
            )?;
            let list = (0..n)
                .map(|i| {
                    let id = u32::from(half(m, h + 0x482 + i * 2)?);
                    make_skill(m, s, owner.clone(), id, true, demon)
                })
                .collect::<Option<Vec<_>>>()?;
            if owner.species != 0 {
                for i in 0..8 {
                    let id = u32::from(half(m, h + 0x4a2 + i * 2)?);
                    if !(1..=500).contains(&id) {
                        break;
                    }
                    future.push(crate::battle::skill_icon(m, id));
                }
            }
            (list, 0, row, n as usize)
        } else {
            let list = (start..start + visible)
                .map(|i| lookup(m, c, s, i, demon))
                .collect::<Option<Vec<_>>>()?;
            (list, start as usize, row as usize, count as usize)
        };
        let help = if sort.is_some() {
            format!(
                "{}\n{}",
                string(m, root + 0x4d0, 64)?,
                string(m, root + 0x510, 64)?
            )
        } else {
            crate::battle::skill_help(m, list[row].entry.id?).unwrap_or_default()
        };
        let keys = if closing {
            Vec::new()
        } else {
            let View::Actions(keys) = crate::game::read_actions(m, true)? else {
                return None;
            };
            keys
        };
        Some(Self {
            have,
            future,
            patients: if have {
                Patients::default()
            } else {
                Patients::read(m, s)?
            },
            list,
            row,
            start,
            count,
            sort,
            keys,
            help,
            macca: m.plain_read32(s + 0x8c)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn have_checks_the_owner_and_uses_a_separate_cursor() {
        assert_eq!(learned_row(0, 0xffff, 5, 3), Some(3));
        assert_eq!(learned_row(249, 249, 3, 2), Some(2));
        assert_eq!(learned_row(249, 249, 3, 10), None);
        assert_eq!(learned_row(426, 249, 2, 0), None);
        for n in [0, 9, u32::MAX] {
            assert_eq!(learned_row(0, 0xffff, n, 0), None);
        }
    }
    #[test]
    fn an_empty_page_waits_for_its_own_strip() {
        let back = Action(Pad::B, "Back");
        assert!(nothing_to_cast(&[back.clone()]));
        for key in [
            Action(Pad::Y, "Zoom out"),
            Action(Pad::X, "Sort"),
            Action(Pad::A, "OK"),
        ] {
            assert!(!nothing_to_cast(&[key, back.clone()]));
        }
        assert!(!nothing_to_cast(&[]));
    }
    #[test]
    fn sort_rejects_other_grids_and_stale_rows() {
        for i in 0..6 {
            assert_eq!(sort_cursor(6, i), Some(i as usize));
        }
        assert_eq!(sort_cursor(3, 1), None);
        assert_eq!(sort_cursor(6, 6), None);
    }
}
