//! Special Fusion has a private cursor. Its ordered IDs share a buffer with
//! ordinary search, whose old count and cursor survive on entry.
use super::{byte, half, ptr, table, Demon, Fusion, Memory};

pub(crate) fn concealed(m: &Memory, species: u16) -> bool {
    let Some(f) = ptr(m, 0x43dd68) else {
        return false;
    };
    if m.plain_read32(f + 0x420) != Some(1) || m.plain_read32(f + 0x408) != Some(27) {
        return false;
    }
    // Status can also be opened on a parent. Its source is local to
    // this recipe, even when that parent has a recipe of its own.
    match byte(m, f + 0x6ce0) {
        Some(0) if half(m, f + 0x5210) == Some(species) => {
            ptr(m, 0x43e2ac).is_none_or(|s| !revealed(m, f, s, species))
        }
        Some(i @ 1..=4) if half(m, f + 0x5210 + 2 * u32::from(i)) == Some(species) => {
            !matches!(byte(m, f + 0x5229 + u32::from(i)), Some(1 | 3))
        }
        _ => true,
    }
}

// F+933c is in unlock order. The guest joins the displayed species
// to the result at the end of the UniteTable record (0x215cc4).
fn recipe(m: &Memory, f: u32, result: u16) -> Option<u32> {
    let (table, count) = table(m, 5, 4, 28)?;
    let recipes = u32::from(half(m, f + 0x9338)?);
    if recipes > count.min(68) {
        return None;
    }
    (0..recipes).find_map(|i| {
        let index = u32::from(half(m, f + 0x933c + 2 * i)?);
        if index >= count {
            return None;
        }
        let at = table + index * 28;
        (half(m, at + 26)? == result).then_some(at)
    })
}

fn stock_slot(m: &Memory, s: u32, id: u16) -> Option<u32> {
    for i in 0..24 {
        let slot = u32::from(byte(m, s + 0x917c + i)?);
        if slot >= 24 {
            continue;
        }
        let at = s + 0x604 * slot;
        if half(m, at + 0x162)? == id {
            return Some(at);
        }
    }
    None
}

fn eligible_slot(m: &Memory, s: u32, id: u16) -> Option<u32> {
    let at = stock_slot(m, s, id)?;
    (half(m, at + 0x160)? & 0x404 == 0).then_some(at)
}

// The list, cards and detail sheet all call 0x29ba58. Every parent
// must be eligible in stock or registered in the book. F+93dc is the
// transient unlock notification and is empty after a cold load.
fn revealed(m: &Memory, f: u32, s: u32, result: u16) -> bool {
    let Some(at) = recipe(m, f, result) else {
        return false;
    };
    complete(
        |i| half(m, at + 2 + 2 * i),
        |id| !super::unregistered(m, s, id).unwrap_or(true) || eligible_slot(m, s, id).is_some(),
    )
}

fn complete(parent: impl Fn(u32) -> Option<u16>, available: impl Fn(u16) -> bool) -> bool {
    for i in 0..=4 {
        match parent(i) {
            Some(0) => return i >= 2,
            Some(id) if i < 4 && available(id) => (),
            _ => return false,
        }
    }
    false
}

pub(super) fn entry(m: &Memory, f: u32, s: u32, id: u16) -> Option<Demon> {
    let mut d = Demon::read(m, id)?;
    if !revealed(m, f, s, id) {
        d.name = "???".into();
    } else {
        // A result can still be inspected while already owned. Keep its
        // recipe level and mark ownership independently of parent eligibility.
        d.stock = stock_slot(m, s, id).is_some();
    }
    Some(d)
}

fn selection(count: u32, offset: u32, row: u32) -> Option<usize> {
    let i = offset.checked_add(row)?;
    ((1..=68).contains(&count) && i < count).then_some(i as usize)
}

pub(super) fn read(m: &Memory, f: u32, phase: u32) -> Option<Fusion> {
    let w = |at| m.plain_read32(f + at);
    let n = w(0x928c)?;
    let row = selection(n, w(0x9294)?, w(0x9290)?)?;
    if w(0x6670)? != n || w(0x420)? != 1 {
        return None;
    }
    let species = (0..n)
        .map(|i| half(m, f + 0x6278 + 2 * i).filter(|&id| id != 0))
        .collect::<Option<_>>()?;
    Some(Fusion::Result {
        species,
        row,
        sort: phase == 12,
    })
}

pub(super) fn components(m: &Memory, f: u32, s: u32, result: u16) -> Option<Vec<Demon>> {
    let base = recipe(m, f, result)?;
    let n = u32::from(half(m, f + 0x933a)?);
    if !(2..=4).contains(&n) || half(m, base + 2 + 2 * n)? != 0 {
        return None;
    }
    (0..n)
        .map(|i| {
            let id = half(m, base + 2 + 2 * i)?;
            let mut d = Demon::read(m, id)?;
            // 0x186710 uses the source type per component. Stock can
            // contain an ineligible copy even when the book supplies it.
            if half(m, f + 0x5210)? != result || half(m, f + 0x5212 + 2 * i)? != id {
                return None;
            }
            match byte(m, f + 0x522a + i)? {
                1 => {
                    d.level = byte(m, eligible_slot(m, s, id)? + 0x164)?;
                    d.stock = true;
                }
                3 => d.level = byte(m, s + 0xc1f8 + 52 * u32::from(id))?,
                _ => d.name = "???".into(),
            }
            Some(d)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_sources_are_required_even_after_an_unlock_notice() {
        let ids = [15, 27, 39, 0];
        let parent = |i: u32| ids.get(i as usize).copied();
        let book = [15, 27];
        assert!(!complete(parent, |id| book.contains(&id)));
        assert!(complete(parent, |id| book.contains(&id) || id == 39));
        assert!(!complete(
            |i| [15, 27, 39, 50, 0].get(i as usize).copied(),
            |id| id != 50
        ));
        assert!(!complete(|_| None, |_| true));
        assert!(!complete(|_| Some(0), |_| true));
    }
    #[test]
    fn special_cursor_validates_the_live_grid() {
        assert_eq!(selection(7, 3, 3), Some(6));
        assert_eq!(selection(3, 0, 2), Some(2));
        for bad in [(0, 0, 0), (3, 0, 3), (69, 0, 0), (3, u32::MAX, 1)] {
            assert_eq!(selection(bad.0, bad.1, bad.2), None);
        }
    }
}
