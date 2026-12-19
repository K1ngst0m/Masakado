//! IV USA Main, Challenge and Delivery quest sheets.
use crate::game::{ptr, read_actions, string, Action, View};
use crate::pages::{half, table};
use zakuro_core::memory::Memory;
#[derive(Debug, Clone, PartialEq)]
pub struct QuestRow {
    pub id: u16,
    pub name: String,
    pub new: bool,
    pub icon: Option<u16>,
    pub status: &'static str,
    pub done: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub client: String,
    pub reward: String,
    pub stars: u16,
    pub task: String,
    pub body: Vec<Vec<(String, bool)>>,
    pub tally: String,
    pub brief: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Challenges {
    pub rows: Vec<QuestRow>,
    pub main: bool,
    pub switching: bool,
    pub total: usize,
    pub row: usize,
    pub start: usize,
    pub sort: Option<usize>,
    pub help: [String; 2],
    pub keys: Vec<Action>,
    pub sheet: Sheet,
}

// These are live, substituted text runs. A quest can change the request or
// complete a step without changing its title or the controller row.
fn lines(m: &Memory, at: u32) -> Option<Vec<Vec<(String, bool)>>> {
    let desc = ptr(m, at)?;
    let data = ptr(m, desc)?;
    let n = m.plain_read32(desc + 8)?;
    if !(1..=1024).contains(&n) {
        return None;
    }
    let mut marked = false;
    let mut out = vec![Vec::new()];
    let mut bytes = Vec::new();
    let flush = |line: &mut Vec<(String, bool)>, bytes: &mut Vec<u8>, red| {
        if bytes.is_empty() {
            return;
        }
        let decoded = encoding_rs::SHIFT_JIS.decode_without_bom_handling(bytes).0;
        let text = decoded
            .chars()
            .map(|c| match c {
                '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap(),
                '　' => ' ',
                '−' => '-',
                _ => c,
            })
            .collect();
        line.push((text, red));
        bytes.clear();
    };
    let mut i = 0;
    while i < n {
        let code = half(m, data + 32 * i)?;
        i += 1;
        match code {
            0xf801 => {
                flush(out.last_mut()?, &mut bytes, marked);
                out.push(Vec::new())
            }
            0xf804 if i < n => {
                flush(out.last_mut()?, &mut bytes, marked);
                marked = half(m, data + 32 * i)? == 5;
                i += 1
            }
            0xffff | 0xf802 => break,
            0x20..=0x7e => bytes.push(code as u8),
            0x8100..=0xf7ff => bytes.extend(code.to_be_bytes()),
            _ => (),
        }
    }
    flush(out.last_mut()?, &mut bytes, marked);
    while out.last().is_some_and(Vec::is_empty) {
        out.pop();
    }
    Some(out)
}
fn status(main: bool, taken: bool, delivery: bool, flags: u32) -> &'static str {
    if flags & 8 != 0 {
        "Done"
    } else if main && flags & 2 != 0 {
        "Active"
    } else if taken {
        "Taken"
    } else if delivery {
        "Delivery"
    } else {
        ""
    }
}
fn reward(m: &Memory, at: u32, repeat: bool) -> Option<String> {
    let r = at
        + if repeat && half(m, at + 352)? != 0 {
            352
        } else {
            340
        };
    let id = u32::from(half(m, r + 2)?);
    let qty = half(m, r + 4)?;
    match half(m, r)? {
        3 => Some(format!("{qty} Macca")),
        1 if (1..=60).contains(&id) => {
            let (p, n) = table(m, 8, 1, 128)?;
            if id > n {
                return None;
            }
            Some(format!("{} ×{qty}", string(m, p + 128 * (id - 1), 32)?))
        }
        _ => None,
    }
}
impl Challenges {
    pub fn read(m: &Memory) -> Option<Self> {
        let q = ptr(m, 0x43dd50)?;
        let s = ptr(m, 0x43e2ac)?;
        let root = ptr(m, 0x43da2c)?;
        let phase = m.plain_read32(q + 4)?;
        let switching = matches!(phase, 4 | 5);
        // The story popup retains a populated list cursor while Info and
        // Note slide. The return phase distinguishes it from the camp list.
        if switching && m.plain_read32(q + 0xc)? == 29 {
            return None;
        }
        let sort = match phase {
            2 | 4 | 5 => None,
            30 => {
                let z = ptr(m, 0x43dd24)?;
                let i = m.plain_read32(z + 0x7a8)?;
                if i >= 5 || m.plain_read32(z + 0x798)? != 5 {
                    return None;
                }
                Some(i as usize)
            }
            _ => return None,
        };
        // Both lists are populated even while browsing only one of them.
        // +65c changes while the cursor animates. The owner stays stable.
        let main = m.plain_read32(q + 0x5c4)? == 1;
        let (cursor, list, slot, cap) = if main {
            (q + 0x5fc, q + 0x6c4, 27, 99)
        } else {
            (q + 0x660, q + 0x78a, 28, 130)
        };
        if !matches!(m.plain_read32(cursor)?, 6 | 7) {
            return None;
        }
        let n = m.plain_read32(cursor + 28)?;
        let row = m.plain_read32(cursor + 32)?;
        let start = m.plain_read32(cursor + 36)?;
        if n > cap || row >= 10 || start.checked_add(row)? >= n {
            return None;
        }
        let (base, len) = table(m, slot, 0, 436)?;
        if len > 256 {
            return None;
        }
        let taken = half(m, s + 0xc1e4)?;
        let mut rows = Vec::new();
        let mut selected = None;
        for i in start..n.min(start + 10) {
            let id = half(m, list + 2 * i)?;
            if id == 0 || id > 230 {
                return None;
            }
            let at = (0..len)
                .map(|r| base + 436 * r)
                .find(|&a| half(m, a) == Some(id))?;
            let flags = m.plain_read32(s + 0xbba4 + 4 * u32::from(id))?;
            let delivery = !main && half(m, at + 364)? == 1;
            if i == start + row {
                selected = Some((at, flags, delivery));
            }
            rows.push(QuestRow {
                id,
                name: string(m, at + 8, 48)?,
                // The type icon and unread tag coexist, even on the quest
                // just accepted. NEW is cleared only after moving away.
                new: flags & 32 != 0,
                icon: crate::pages::byte(m, at + 6)
                    .filter(|v| *v < 7)
                    .map(|n| 27 + u16::from(n)),
                done: flags & 8 != 0,
                status: status(main, id == taken, delivery, flags),
            });
        }
        let (at, flags, delivery) = selected?;
        let keys = match read_actions(m, true) {
            Some(View::Actions(keys)) if !switching => keys,
            _ if switching => Vec::new(),
            _ => return None,
        };
        let brief = m.plain_read32(q + 0x5c8)? == 1;
        let task = lines(m, q + 0x5d8)?
            .iter()
            .map(|row| row.iter().map(|(s, _)| s.as_str()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        // A main quest keeps both substituted descriptions alive. A
        // challenge instead uses its second tab for the objective tally.
        let desc = if main && brief { 0x5dc } else { 0x5d4 };
        let mut body = lines(m, q + desc)?;
        let mut tally = String::new();
        let target = u32::from(half(m, at + 366)?);
        let need = half(m, at + 368)?;
        if delivery && (831..=950).contains(&target) {
            let have = half(m, s + 0x9874 + 2 * (target - 831))?;
            tally = format!("On hand   {have}    /    Required   {need}");
            if brief {
                let (p, n) = table(m, 8, 0, 88)?;
                if target - 831 >= n {
                    return None;
                }
                let name = string(m, p + (target - 831) * 88, 32)?;
                body = vec![vec![(format!("{name}   {have}/{need}"), false)]];
                if have >= need {
                    body.push(vec![]);
                    body.push(vec![("The requested items are ready.".into(), false)]);
                    body.push(vec![("Deliver them to K's Tavern.".into(), false)]);
                }
            }
        } else if !main && brief && half(m, at + 364)? == 2 {
            let (p, n) = table(m, 1, 1, 32)?;
            if target >= n {
                return None;
            }
            let name = string(m, p + target * 32, 32)?;
            let have = half(m, s + 0xc1e6)?;
            body = vec![vec![(format!("{name}   {have}/{need}"), false)]];
        }
        let sheet = Sheet {
            task,
            body,
            tally,
            brief,
            client: string(m, at + 184, 48)?,
            reward: reward(m, at, flags & 8 != 0).unwrap_or_default(),
            stars: half(m, at + 336)?.saturating_sub(1).clamp(1, 8),
        };
        Some(Self {
            main,
            switching,
            rows,
            sheet,
            row: row as usize,
            start: start as usize,
            total: n as usize,
            sort,
            keys,
            help: [string(m, root + 0x4d0, 64)?, string(m, root + 0x510, 64)?],
        })
    }
}
#[cfg(test)]
mod tests {
    use super::status;
    #[test]
    fn repeatable_and_unread_are_independent() {
        assert_eq!(status(false, false, true, 0x3b), "Done");
        assert_eq!(status(false, false, true, 0x23), "Delivery");
        assert_eq!(status(false, true, false, 3), "Taken");
        assert_eq!(status(true, false, false, 0x23), "Active");
        assert_eq!(status(true, false, false, 0x1d), "Done");
    }
}

// By the time the NPC requests a delivery the list task has been freed.
// The choice window publishes both the required item and the live count.
pub(crate) fn held_item(m: &Memory, w: u32) -> Option<(String, u32)> {
    if m.plain_read32(w + 0x64)? != 1 {
        return None;
    }
    let id = u16::try_from(m.plain_read32(w + 0x68)?).ok()?;
    if id == 0 {
        return None;
    }
    let (base, count) = table(m, 8, 0, 88)?;
    let item = (0..count.min(120))
        .map(|i| base + i * 88)
        .find(|&at| half(m, at + 80) == Some(id))?;
    Some((string(m, item, 32)?, m.plain_read32(w + 0x6c)?))
}
