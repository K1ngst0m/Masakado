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
    ptr(m, 0x43e2ac)
        .and_then(|s| flags(m, s, species))
        .is_none_or(|bits| hidden(bits) && !revealed(m, f, species))
}

fn flags(m: &Memory, s: u32, id: u16) -> Option<u8> {
    byte(m, s + 0xc20e + 52 * u32::from(id))
}

fn hidden(bits: u8) -> bool {
    // Seen species can still be masked. NEW uses the separate book flags.
    bits & 1 == 0
}

// The controller records complete special recipes by UniteTable index,
// not by species, displayed row or NEW bit. Do not use that list to
// reveal an unavailable ingredient of a different recipe.
fn revealed(m: &Memory, f: u32, result: u16) -> bool {
    let Some(n @ 1..=68) = byte(m, f + 0x942c) else {
        return false;
    };
    let Some((table, count)) = table(m, 5, 4, 28) else {
        return false;
    };
    (0..u32::from(n)).any(|i| {
        let Some(index) = byte(m, f + 0x93dc + i).map(u32::from) else {
            return false;
        };
        index < count && half(m, table + 28 * index + 26) == Some(result)
    })
}

pub(super) fn entry(m: &Memory, f: u32, s: u32, id: u16) -> Option<Demon> {
    let mut d = Demon::read(m, id)?;
    if hidden(flags(m, s, id)?) && !revealed(m, f, id) {
        d.name = "???".into();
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
    let (table, count) = table(m, 5, 4, 28)?;
    let recipes = u32::from(half(m, f + 0x9338)?);
    let n = u32::from(half(m, f + 0x933a)?);
    if !(2..=4).contains(&n) || recipes > count.min(68) {
        return None;
    }
    // F+933c is in unlock order, not current sort order. Join on the
    // result ID at the end of each UniteTable record.
    let base = (0..recipes).find_map(|i| {
        let index = u32::from(half(m, f + 0x933c + 2 * i)?);
        if index >= count {
            return None;
        }
        let at = table + index * 28;
        (half(m, at + 26)? == result).then_some(at)
    })?;
    if half(m, base + 2 + 2 * n)? != 0 {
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
                    let slot = (0..24).find(|&j| half(m, s + 0x604 * j + 0x162) == Some(id))?;
                    d.level = byte(m, s + 0x604 * slot + 0x164)?;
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
    fn special_separates_the_name_from_new() {
        assert!(hidden(0));
        assert!(hidden(2));
        assert!(!hidden(3));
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
