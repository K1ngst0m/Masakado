//! Shop transactions. The guest owns prices, equipped items and debits.
//! Keep the quantity editor separate from each later dialogue cursor.
use crate::{
    game::{choices, ptr, read_actions, string, Action, View},
    pages::{byte, half, table},
};
use zakuro_core::memory::Memory;

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub name: String,
    pub id: u16,
    pub have: u32,
    pub power: Option<u32>,
    pub price: u32,
    pub new: bool,
    pub icon: u16,
    pub worn: bool,
    record: u32,
}

impl Item {
    fn read(m: &Memory, s: u32, id: u16, new: bool, sale: bool) -> Option<Self> {
        let (section, stride, first, price_at) = match id {
            1..=60 => (1, 128, 1, 120),
            61..=830 => (2, 168, 61, 156),
            1351..=2050 => (4, 48, 0, 44),
            _ => return None,
        };
        let (base, n) = table(m, 8, section, stride)?;
        let record = if section == 4 {
            (0..n.min(800))
                .map(|i| base + i * stride)
                .find(|&at| half(m, at + 32) == Some(id))?
        } else {
            let i = u32::from(id) - first;
            if i >= n {
                return None;
            }
            let at = base + i * stride;
            if section == 2 && half(m, at + 80)? != id {
                return None;
            }
            at
        };
        let kind = if section == 2 {
            byte(m, record + 82)?
        } else {
            0
        };
        let icon = match section {
            1 => u16::from(byte(m, record + 108)?),
            2 => match kind {
                2 => 15,
                3 => 16,
                4..=7 => 14 + u16::from(kind),
                8 => 17,
                _ => return None,
            },
            _ => 22,
        };
        let worn = sale && section == 2 && (0..7).any(|i| half(m, s + 0x90 + 2 * i) == Some(id));
        let power = if section == 2 && !sale {
            let stat = match kind {
                4..=6 => 102,
                7 => 104,
                _ => 84,
            };
            Some(u32::from(half(m, record + stat)?))
        } else {
            None
        };
        let have = if section == 4 {
            0
        } else {
            u32::from(half(m, s + 0x9962 + 2 * u32::from(id))?)
        };
        Some(Self {
            id,
            name: string(m, record, 32)?,
            price: m.plain_read32(record + price_at + if sale { 4 } else { 0 })?,
            worn,
            icon,
            new,
            record,
            power,
            have,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub caption: &'static str,
    pub rows: Vec<String>,
    pub row: usize,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shop {
    pub sale: bool,
    pub title: &'static str,
    pub money: u32,
    pub items: Vec<Item>,
    pub equipped: Option<Item>,
    pub start: usize,
    pub count: usize,
    pub row: usize,
    pub qty: Option<u32>,
    pub menu: Option<Menu>,
    pub keys: Vec<Action>,
    pub help: [String; 2],
    pub tag: &'static str,
}

impl Shop {
    pub fn cursor(&self) -> usize {
        self.menu.as_ref().map_or(self.start + self.row, |a| a.row)
    }
    pub fn movement(&self, to: usize) -> Option<(usize, usize)> {
        match self.menu.as_ref() {
            Some(x) if to < x.rows.len() => Some((x.row, to)),
            None if self.tag == "shop_list" && to < self.count => Some((self.start + self.row, to)),
            _ => None,
        }
    }
    pub fn read(m: &Memory) -> Option<Self> {
        let q = ptr(m, ptr(m, 0x44e050)? + 0x18)?;
        let mode = m.plain_read32(q + 4)?;
        if !(2..=11).contains(&mode) {
            return None;
        }
        let phase = m.plain_read32(q + 8)?;
        let s = ptr(m, 0x43e2ac)?;
        let r = ptr(m, 0x43da2c)?;
        // The strip is briefly hidden when a modal opens. The list and
        // merchant must stay in place, with no hidden targets to click.
        let keys = match read_actions(m, true) {
            Some(View::Actions(keys)) => keys,
            _ if matches!(mode, 4..=11) => Vec::new(),
            _ => return None,
        };
        let mut page = Self {
            title: "Shop",
            money: m.plain_read32(s + 0x8c)?,
            keys,
            tag: "shop_list",
            help: [0x4d0, 0x510].map(|o| string(m, r + o, 64).unwrap_or_default()),
            ..Self::default()
        };
        let prompt = |caption| {
            let View::Choice { rows, row, .. } = choices(m)? else {
                return None;
            };
            Some(Menu { caption, rows, row })
        };
        match mode {
            2 if page.keys.iter().any(|a| a.1 == "Settle") => {
                page.title = "Appraisal";
                page.tag = "shop_appraise";
                let n = m.plain_read32(q + 0x9d08)?;
                if !(1..=120).contains(&n) {
                    return None;
                }
                page.count = n as usize;
                for i in 0..n.min(10) {
                    let at = q + 0x9d1c + 8 * i;
                    let mut item = Item::read(m, s, half(m, at + 2)?, false, false)?;
                    item.have = u32::from(half(m, at + 4)?);
                    page.items.push(item);
                }
            }
            3 => {
                page.menu = Some(prompt("Shop")?);
                page.tag = "shop_home";
                return Some(page);
            }
            4..=11 => {
                if mode == 4 {
                    page.tag = "shop_open";
                    page.keys.clear();
                }
                let k = m.plain_read32(q + 0x860)?;
                if k > 8 {
                    return None;
                }
                page.sale = k == 8;
                page.title = if page.sale {
                    *["All Items", "Weapon", "Armor", "Items"]
                        .get(m.plain_read32(q + 0x864)? as usize)?
                } else {
                    [
                        "Sword",
                        "Gun",
                        "Bullets",
                        "Head",
                        "Upper Body",
                        "Lower Body",
                        "Accessory",
                        "Items",
                    ][k as usize]
                };
                if k < 7 {
                    let id = half(m, s + 0x90 + 2 * k)?;
                    page.equipped = Item::read(m, s, id, false, false);
                }
                let grid = q + 0x890 + 0x74 * k;
                let visible = m.plain_read32(grid + 0x10)?;
                let count = m.plain_read32(grid + 0x1c)?;
                if visible > 10 || visible == 0 {
                    return None;
                }
                let row = m.plain_read32(grid + 0x20)?;
                let start = m.plain_read32(grid + 0x24)?;
                if count == 0
                    || count > 1024
                    || start >= count
                    || row >= visible
                    || visible > count - start
                {
                    return None;
                }
                page.start = start as usize;
                page.row = row as usize;
                page.count = count as usize;
                for i in start..start + visible {
                    let at = q + 0xc94 + 0x1002 * k + 4 * i;
                    page.items.push(Item::read(
                        m,
                        s,
                        half(m, at)?,
                        half(m, at + 2)? == 1,
                        page.sale,
                    )?);
                }
                if mode == 8 {
                    let z = ptr(m, 0x43dd24)?;
                    let count = m.plain_read32(z + 0x798)?;
                    let selected = m.plain_read32(z + 0x7a8)?;
                    let labels: &[&str] = if page.sale {
                        &["Item Type", "Price", "On Hand", "Effect"]
                    } else if k == 7 {
                        &["New Product", "Price", "Alphabetic", "Item Type", "On Hand"]
                    } else {
                        &[
                            "New Product",
                            "Price",
                            "Alphabetic",
                            "Item Type",
                            "On Hand",
                            "Effect",
                        ]
                    };
                    if count as usize != labels.len() || selected >= count {
                        return None;
                    }
                    page.tag = "shop_sort";
                    page.menu = Some(Menu {
                        caption: "Sort",
                        row: selected as usize,
                        rows: labels.iter().map(|v| v.to_string()).collect(),
                    });
                    return Some(page);
                }
                if matches!(mode, 9..=11) {
                    match phase {
                        1 | 2 => {
                            page.tag = if phase == 2 {
                                "shop_quantity"
                            } else {
                                "shop_open"
                            };
                            page.qty = Some(m.plain_read32(q + 0x868)?);
                        }
                        6 | 10 => {
                            let caption = if phase == 10 {
                                "Equip"
                            } else if page.sale {
                                "Sell"
                            } else {
                                "Purchase"
                            };
                            page.menu = prompt(caption);
                            page.tag = match (page.menu.is_some(), phase, page.sale) {
                                (true, 10, _) => "shop_equip",
                                (true, _, true) => "shop_sell",
                                (true, _, false) => "shop_buy",
                                (false, _, _) => "shop_message",
                            };
                            if phase == 6 && page.menu.is_none() {
                                page.keys.clear();
                            }
                        }
                        0 | 3..=5 | 7..=9 => {
                            page.tag = "shop_message";
                            if !matches!(phase, 7..=9) {
                                page.keys.clear();
                            }
                        }
                        _ => return None,
                    }
                }
            }
            _ => return None,
        }
        let entry = page.items.get(page.row)?;
        let description = crate::camp::description(m, entry.id.into(), entry.record)
            .unwrap_or_else(|| entry.name.clone());
        let mut lines = description.lines();
        page.help = std::array::from_fn(|_| lines.next().unwrap_or_default().to_owned());
        Some(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sale_scroll_and_modal_have_independent_cursors() {
        let mut page = Shop {
            tag: "shop_list",
            sale: true,
            start: 1,
            row: 9,
            count: 11,
            ..Default::default()
        };
        assert_eq!(page.cursor(), 10);
        assert_eq!(page.movement(1), Some((10, 1)));
        assert_eq!(page.movement(11), None);
        page.tag = "shop_quantity";
        page.qty = Some(0);
        assert_eq!(page.movement(2), None);
        page.tag = "shop_sell";
        page.qty = None;
        page.menu = Some(Menu {
            caption: "Sell",
            rows: vec!["Yes".into(), "No".into()],
            row: 0,
        });
        assert_eq!(page.cursor(), 0);
        assert_eq!(page.movement(1), Some((0, 1)));
        assert_eq!(page.movement(2), None);
        page.tag = "shop_message";
        page.menu = None;
        assert_eq!(page.movement(1), None);
    }
}
