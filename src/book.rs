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
    pub old: u32,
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
impl Book {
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
        if w(0)?
            != if crate::game::updated_tables(m) {
                0x4223cc
            } else {
                0x422014
            }
        {
            return None;
        }
        let phase = w(0x14)?;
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
        let reg = byte(m, p + 0x5a4)? == 1;
        let current = reg && byte(m, p + 0x5a5)? == 1;
        let (tag, title) = match (reg, current) {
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
            rows.push(Row { demon, price, old });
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
                if m.plain_read32(z + 0x798)? != 4 || cursor >= 4 {
                    return None;
                }
                page.focus = cursor as usize;
                page.menu = ["Race", "Level", "Price", "Alphabetic"]
                    .map(String::from)
                    .to_vec();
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
