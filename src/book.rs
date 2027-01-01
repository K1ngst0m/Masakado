//! IV USA Compendium and Register. The child moves independently of its owner.
use crate::{
    game::{choices, ptr, read_actions, string, Action, View},
    mido::Demon,
    pages::{byte, half},
};
use zakuro_core::{memory::Memory, services::hid::PadState as Pad};

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub demon: Demon,
    pub price: Option<u32>,
    /// HP and MP, which Analyze has in place of the cost.
    pub vitals: Option<[u32; 2]>,
    pub old: u32,
    /// Its level is higher than the one on record.
    pub grown: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    pub tag: &'static str,
    pub title: &'static str,
    pub money: u32,
    pub rows: Vec<Row>,
    pub start: usize,
    pub count: usize,
    pub row: usize,
    pub menu: Vec<String>,
    pub focus: usize,
    pub caption: &'static str,
    pub help: [String; 2],
    pub keys: Vec<Action>,
    /// Ticks since it was left for Mido, if it was.
    pub away: Option<u8>,
    pub turn: Option<crate::status::Turn>,
}
fn window(count: u32, first: u32, row: u32) -> Option<u32> {
    let visible = count.checked_sub(first)?.min(10);
    (count <= 1280 && row < visible).then_some(visible)
}
fn quote(value: &str) -> Option<u32> {
    let digits = value.trim();
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}
/// What the list is doing, in the numbers of the Compendium, and whether it is
/// that of Analyze in Camp. The game has one class for each of the two.
pub(crate) fn phase(m: &Memory, p: u32) -> Option<(u32, bool)> {
    let updated = crate::game::updated_tables(m);
    let [book, analyze] = if updated {
        [0x4223cc, 0x422400]
    } else {
        [0x422014, 0x422048]
    };
    let phase = m.plain_read32(p + 0x14)?;
    match m.plain_read32(p)? {
        class if class == book => Some((phase, false)),
        class if class == analyze => Some((
            match phase {
                0..=2 => phase,
                // Sort, a tab of one demon, back from that, and out of here.
                3 => 6,
                4 => 9,
                5 => 10,
                6..=8 => phase + 5,
                _ => return None,
            },
            true,
        )),
        _ => None,
    }
}

/// HP and MP as Analyze has them, from the record of the demon.
fn vitals(m: &Memory, id: u16) -> Option<[u32; 2]> {
    let (base, n) = crate::pages::table(m, 0, 1, 168)?;
    let at = base + u32::from(id) * 168;
    if u32::from(id) >= n || half(m, at)? != id {
        return None;
    }
    Some([m.plain_read32(at + 4)?, m.plain_read32(at + 8)?])
}

impl Book {
    /// Whether it is the list of Analyze, where nothing is for sale.
    pub fn analyzes(&self) -> bool {
        self.title == "Analyze"
    }

    pub fn movement(&self, to: usize) -> Option<(usize, usize)> {
        if !self.menu.is_empty() {
            (to < self.menu.len()).then_some((self.focus, to))
        } else if matches!(self.tag, "book" | "register" | "registered")
            && (self.start..self.start + self.rows.len()).contains(&to)
        {
            Some((self.start + self.row, to))
        } else {
            None
        }
    }
    pub fn read(m: &Memory) -> Option<Self> {
        let p = ptr(m, ptr(m, 0x43da10)? + 0x18)?;
        let w = |off| m.plain_read32(p + off);
        let (phase, analyze) = phase(m, p)?;
        if !matches!(phase, 2..=8 | 10..=13) || !matches!(w(0x30)?, 6 | 7) {
            return None;
        }
        let start = w(0x54)?;
        let count = w(0x4c)?;
        let row = w(0x50)?;
        let len = window(count, start, row)?;
        if len != w(0x40)? || count != w(0x5a8)? {
            return None;
        }
        let s = ptr(m, 0x43e2ac)?;
        let reg = !analyze && byte(m, p + 0x5a4)? == 1;
        let current = reg && byte(m, p + 0x5a5)? == 1;
        let (tag, title) = match (reg, current) {
            _ if analyze => ("book", "Analyze"),
            (false, _) => ("book", "Demon Compendium"),
            (true, true) => ("register", "Register   /   Current stock"),
            (true, false) => ("registered", "Register   /   Previous entry"),
        };
        let keys = match read_actions(m, true) {
            _ if phase == 4 || phase >= 10 => Vec::new(),
            Some(View::Actions(keys)) => keys,
            _ => return None,
        };
        let mut rows = Vec::with_capacity(len as usize);
        for i in 0..len {
            let at = p + 0x5ac + (start + i) * 32;
            let id = half(m, at)?;
            let mut demon = Demon::read(m, id)?;
            demon.level = byte(m, at + 12 + u32::from(current))?;
            demon.stock = !reg && (0..24).any(|slot| half(m, s + 0x162 + slot * 0x604) == Some(id));
            let old = m.plain_read32(at + 8)?;
            // 0x22d548 writes the prospective quote per *visible* row.
            // The record itself retains the cost before registration.
            let price = if current {
                string(m, 0x49361c + i * 32, 12).and_then(|v| quote(&v))
            } else {
                Some(old)
            };
            let grown = current && demon.level > byte(m, at + 12)?;
            rows.push(Row {
                demon,
                price,
                vitals: if analyze { vitals(m, id) } else { None },
                old,
                grown,
            });
        }
        let help = crate::status::normal_attack_help(m);
        let mut page = Self {
            tag,
            title,
            rows,
            start: start as usize,
            count: count as usize,
            row: row as usize,
            focus: row as usize,
            menu: vec![],
            caption: "",
            help,
            keys,
            away: matches!(phase, 11..=13).then_some(0),
            turn: None,
            money: m.plain_read32(s + 0x8c)?,
        };
        match phase {
            2 => {}
            // The debit animates while the normal keys are already published.
            4 | 10..=13 => page.tag = "book_return",
            6 => {
                let z = ptr(m, 0x43dd24)?;
                let root = ptr(m, 0x43da2c)?;
                let cursor = m.plain_read32(z + 0x7a8)?;
                let orders: &[&str] = if analyze {
                    &["Race", "Level", "HP", "MP", "Alphabetic"]
                } else {
                    &["Race", "Level", "Price", "Alphabetic"]
                };
                let count = orders.len() as u32;
                if m.plain_read32(z + 0x798)? != count || cursor >= count {
                    return None;
                }
                page.focus = cursor as usize;
                page.menu = orders.iter().map(|s| s.to_string()).collect();
                page.help = [0x4d0, 0x510].map(|o| string(m, root + o, 64).unwrap_or_default());
                page.tag = "book_sort";
                page.caption = "Sort";
            }
            3 | 7 | 8 => {
                if let Some(View::Choice { rows, row, .. }) = choices(m) {
                    page.tag = "book_confirm";
                    page.caption = match phase {
                        3 => "Summon",
                        7 => "Register",
                        _ => "Register All",
                    };
                    page.focus = row;
                    page.menu = rows;
                } else {
                    // The previous button captions can survive until the
                    // actual Yes/No cursor is released by the script.
                    page.tag = "book_prompt";
                    page.keys = if ptr(m, 0x43e190)
                        .and_then(|a| m.plain_read32(a + 8))
                        .map(|v| v & 0xffff)
                        == Some(0xb02)
                    {
                        vec![Action(Pad::A, "Next")]
                    } else {
                        vec![]
                    };
                }
            }
            5 => {
                page.tag = "book_notice";
                if !page.keys.iter().any(|a| a.1 == "Next") {
                    page.keys.clear();
                }
            }
            _ => return None,
        }
        Some(page)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visible_rows() {
        assert_eq!(window(11, 1, 9), Some(10));
        assert_eq!(window(11, 2, 9), None);
        assert_eq!(window(3, u32::MAX, 0), None);
        assert_eq!(window(3, 0, 2), Some(3));
    }
    #[test]
    fn prospective_quote() {
        assert_eq!(quote("    1342"), Some(1342));
        assert_eq!(quote("     ???"), None);
        assert_eq!(quote("  0"), Some(0));
    }
}
