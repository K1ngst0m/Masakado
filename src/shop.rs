//! Shop transactions. The guest owns prices, equipped items and debits.
//! Keep the quantity editor separate from each later dialogue cursor.
use crate::{
    game::{coming_choices, ptr, read_actions, string, Action, View},
    pages::{byte, half, table},
};
use zakuro_core::memory::Memory;

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(test, derive(Default))]
pub struct Item {
    pub name: String,
    pub id: u16,
    pub have: u32,
    pub power: Option<u32>,
    pub gun_range: Option<(&'static str, String)>,
    pub armor: Option<[u16; 2]>,
    pub price: u32,
    pub new: bool,
    pub promotion: bool,
    pub icon: u16,
    pub worn: bool,
    record: u32,
}

pub const GEAR: [&str; 7] = [
    "Sword",
    "Gun",
    "Bullet",
    "Head",
    "Upper Body",
    "Lower Body",
    "Accessory",
];

/// Logical top of the fitting list, just below the projected stat strips.
pub(crate) const FITTING_TOP: i32 = 264;

// Gun and bullet are absent from the early-game command rail. Inventory
// records, however, keep their positions even when a command is missing.
pub fn slots(count: usize) -> Option<&'static [usize]> {
    match count {
        5 => Some(&[0, 3, 4, 5, 6]),
        7 => Some(&[0, 1, 2, 3, 4, 5, 6]),
        _ => None,
    }
}
impl Item {
    pub fn description(&self, m: &Memory) -> String {
        crate::camp::description(m, self.id.into(), self.record)
            .unwrap_or_else(|| self.name.clone())
    }
    pub fn equipped(m: &Memory, s: u32, k: usize) -> Option<Self> {
        let id = half(m, s + 0x90 + 2 * k as u32)?;
        Item::read(m, s, id, false)
    }

    fn read(m: &Memory, s: u32, id: u16, sale: bool) -> Option<Self> {
        let (section, stride, first, price_at) = match id {
            1..=60 => (1, 128, 1, 120),
            61..=830 => (2, 168, 61, 156),
            1351..=2050 => (4, 48, 0, 44),
            _ => return None,
        };
        let (base, n) = table(m, 8, section, stride)?;
        let record = if let Some(item) = crate::addons::item(m, id) {
            item
        } else if section == 4 {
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
            new: false,
            promotion: false,
            record,
            power,
            gun_range: if kind == 3 && !sale {
                crate::camp::gun_range(byte(m, record + 89)?, byte(m, record + 88)?)
            } else {
                None
            },
            armor: if matches!(kind, 4..=7) {
                Some([half(m, record + 102)?, half(m, record + 104)?])
            } else {
                None
            },
            have,
        })
    }
}

// The merchant's offer is a run of three half words: a tag, the item and
// how many of it are sold.
fn appraised(m: &Memory, q: u32, i: u32) -> Option<(u16, u16)> {
    let at = q + 0x9d1c + 6 * i;
    Some((half(m, at + 2)?, half(m, at + 4)?))
}

// The offer scrolls like any other list: its first row, the rows in view and
// the selected one among them.
fn appraisal_rows(m: &Memory, q: u32, count: u32) -> Option<(u32, u32, u32)> {
    let grid = q + 0x9cb8;
    let visible = m.plain_read32(grid + 0x10)?;
    let row = m.plain_read32(grid + 0x20)?;
    let start = m.plain_read32(grid + 0x24)?;
    ((1..=10).contains(&visible) && row < visible && visible <= count && start <= count - visible)
        .then_some((start, visible, row))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub caption: &'static str,
    pub rows: Vec<String>,
    pub row: usize,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shop {
    pub fitting: bool,
    pub sale: bool,
    pub equipment: bool,
    pub title: &'static str,
    pub money: u32,
    pub items: Vec<Item>,
    pub equipped: Option<Item>,
    pub start: usize,
    pub count: usize,
    pub row: usize,
    pub quote: Option<Quote>,
    pub menu: Option<Menu>,
    pub keys: Vec<Action>,
    pub help: [String; 2],
    pub tag: &'static str,
}

// USA 23095c (selling) and 231010 (buying). The list carries the
// percentage paid, not the discount. Round per unit before applying
// the difficulty multiplier and multiplying by the requested quantity.
fn unit_price(base: u32, flags: u16, triple: bool) -> Option<u32> {
    let price = if flags & 2 != 0 {
        base.checked_mul(u32::from((flags >> 2) & 0xff))? / 100
    } else {
        base
    };
    price.checked_mul(if triple { 3 } else { 1 })
}

/// The live limit includes both free inventory space and affordability.
/// The guest retains these words after posting the debit and during Equip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quote {
    pub amount: u32,
    pub limit: u32,
    pub projected: u32,
}

impl Quote {
    fn read(
        phase: u32,
        amount: u32,
        limit: u32,
        price: u32,
        money: u32,
        sale: bool,
    ) -> Option<Self> {
        if !matches!(phase, 1 | 2 | 4..=6) || amount > limit {
            return None;
        }
        let total = amount.checked_mul(price)?;
        let projected = if sale {
            money.checked_add(total)?
        } else {
            money.checked_sub(total)?
        };
        Some(Self {
            amount,
            limit,
            projected,
        })
    }
}

impl Shop {
    pub fn message(&self) -> bool {
        matches!(
            self.tag,
            "shop_buy" | "shop_sell" | "shop_equip" | "shop_message"
        )
    }

    pub fn cursor(&self) -> usize {
        self.menu.as_ref().map_or(self.start + self.row, |a| a.row)
    }
    pub fn movement(&self, to: usize) -> Option<(usize, usize)> {
        match self.menu.as_ref() {
            Some(x) if to < x.rows.len() => Some((x.row, to)),
            None if matches!(self.tag, "shop_list" | "shop_appraise" | "equipment")
                && to < self.count =>
            {
                Some((self.start + self.row, to))
            }
            _ => None,
        }
    }
    fn item_help(&mut self, m: &Memory) -> Option<()> {
        let entry = self.items.get(self.row)?;
        let description = entry.description(m);
        let mut lines = description.lines();
        self.help = std::array::from_fn(|_| lines.next().unwrap_or_default().to_owned());
        Some(())
    }
    pub fn equipment(m: &Memory, c: u32, sort: bool) -> Option<Self> {
        let s = ptr(m, 0x43e2ac)?;
        let k =
            *slots(m.plain_read32(c + 0x6c)? as usize)?.get(m.plain_read32(c + 0x7c)? as usize)?;
        let grid = c + 0x2a4 + 0x64 * k as u32;
        if !matches!(m.plain_read32(grid)?, 6 | 7) {
            return None;
        }
        let count = m.plain_read32(grid + 0x1c)?;
        let start = m.plain_read32(grid + 0x24)?;
        let row = m.plain_read32(grid + 0x20)?;
        let visible = m.plain_read32(grid + 0x10)?;
        let offsets = [0, 120, 240, 290, 410, 530, 650, 770];
        if count > offsets[k + 1] - offsets[k]
            || !(1..=10).contains(&visible)
            || row >= visible
            || start > count
            || visible > count - start
        {
            return None;
        }
        let mut items = Vec::with_capacity(visible as usize);
        for i in start..start + visible {
            let id = half(m, c + 0x1e7c + 2 * (offsets[k] + i))?;
            items.push(Item::read(m, s, id, false)?);
        }
        let keys = match read_actions(m, true) {
            Some(View::Actions(a)) => a,
            _ => vec![],
        };
        let mut equipped = Item::equipped(m, s, k);
        if let Some(worn) = &mut equipped {
            worn.worn = true;
            for item in &mut items {
                item.worn = item.id == worn.id;
            }
        }
        let mut page = Self {
            tag: "equipment",
            equipment: true,
            title: GEAR[k],
            money: m.plain_read32(s + 0x8c)?,
            items,
            equipped,
            row: row as usize,
            start: start as usize,
            count: count as usize,
            keys,
            ..Default::default()
        };
        if sort {
            let labels: &[&str] = match k {
                0 | 1 => &["ATK", "Range", "Attacks", "Alphabetic"],
                2 => &["ATK", "Type", "Effect", "Alphabetic"],
                3 | 5 => &["HP", "STR", "DEX", "MAG", "AGI", "LUC", "Alphabetic"],
                4 => &["HP", "Element Type", "Alphabetic"],
                6 => &["Function", "Alphabetic"],
                _ => return None,
            };
            let z = ptr(m, 0x43dd24)?;
            let root = ptr(m, 0x43da2c)?;
            let selected = m.plain_read32(z + 0x7a8)? as usize;
            if m.plain_read32(z + 0x798)? as usize != labels.len() || selected >= labels.len() {
                return None;
            }
            page.help = [0x4d0, 0x510].map(|o| string(m, root + o, 64).unwrap_or_default());
            page.menu = Some(Menu {
                caption: "Sort",
                row: selected,
                rows: labels.iter().map(|v| v.to_string()).collect(),
            });
            page.tag = "equipment_sort";
        } else {
            page.item_help(m)?;
        }
        Some(page)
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
        // True while it still comes in, when its keys do not work yet.
        let prompt = |caption| {
            let View::Choice {
                rows, row, opening, ..
            } = coming_choices(m)?
            else {
                return None;
            };
            Some((Menu { caption, rows, row }, opening))
        };
        match mode {
            2 if page.keys.iter().any(|a| a.1 == "Settle") => {
                page.title = "Appraisal";
                page.tag = "shop_appraise";
                let n = m.plain_read32(q + 0x9d08)?;
                if !(1..=120).contains(&n) {
                    return None;
                }
                let (start, visible, row) = appraisal_rows(m, q, n)?;
                page.count = n as usize;
                page.start = start as usize;
                page.row = row as usize;
                for i in start..start + visible {
                    let (id, count) = appraised(m, q, i)?;
                    let mut item = Item::read(m, s, id, false)?;
                    item.have = count.into();
                    page.items.push(item);
                }
                page.item_help(m)?;
            }
            3 => {
                let (menu, opening) = prompt("Shop")?;
                page.menu = Some(menu);
                if opening {
                    page.keys.clear();
                }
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
                page.fitting = k < 7;
                if k < 7 {
                    let id = half(m, s + 0x90 + 2 * k)?;
                    page.equipped = Item::read(m, s, id, false);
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
                let triple = !page.sale && byte(m, s + 0x24bb0)? == 2;
                for i in start..start + visible {
                    let at = q + 0xc94 + 0x1002 * k + 4 * i;
                    let mut item = Item::read(m, s, half(m, at)?, page.sale)?;
                    let flags = half(m, at + 2)?;
                    item.new = flags & 1 != 0;
                    item.promotion = flags & 2 != 0;
                    item.price = unit_price(item.price, flags, triple)?;
                    // Selling marks whatever is worn, and buying the piece
                    // that the list is compared with.
                    item.worn |= page.equipped.as_ref().is_some_and(|e| e.id == item.id);
                    page.items.push(item);
                }
                if mode == 8 {
                    let z = ptr(m, 0x43dd24)?;
                    let count = m.plain_read32(z + 0x798)?;
                    let selected = m.plain_read32(z + 0x7a8)?;
                    let labels: &[&str] = if page.sale {
                        &["Item Type", "Price", "On Hand", "Effect"]
                    } else if count == 5 {
                        // Only weapons can also be sorted by effect.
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
                    page.quote = Quote::read(
                        phase,
                        m.plain_read32(q + 0x868)?,
                        m.plain_read32(q + 0x86c)?,
                        page.items.get(page.row)?.price,
                        page.money,
                        page.sale,
                    );
                    match phase {
                        1 | 2 => {
                            page.tag = if phase == 2 {
                                "shop_quantity"
                            } else {
                                "shop_open"
                            };
                            if phase == 1 {
                                page.keys.clear();
                            }
                        }
                        6 | 10 => {
                            let caption = if phase == 10 {
                                "Equip"
                            } else if page.sale {
                                "Sell"
                            } else {
                                "Purchase"
                            };
                            let (menu, opening) = prompt(caption).unzip();
                            page.menu = menu;
                            if opening == Some(true) {
                                page.keys.clear();
                            }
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
                        // The editor is about to open, or has just closed.
                        0 | 3 => {
                            page.tag = "shop_open";
                            page.keys.clear();
                        }
                        4 | 5 | 7..=9 => {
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
        page.item_help(m)?;
        Some(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promotions_follow_the_item_not_the_tab_and_round_before_quantity() {
        let rifle = unit_price(12760, 0x011a, false).unwrap();
        assert_eq!(rifle, 8932);
        assert_eq!(unit_price(10170, 0x011b, false), Some(7119));
        assert_eq!(unit_price(7330, 1, false), Some(7330));
        assert_eq!(unit_price(15, 0x011a, true), Some(30));
        assert_eq!(unit_price(15, 0x011a, false), Some(10));
        assert_eq!(unit_price(15, (150 << 2) | 2, false), Some(22));
        assert_eq!(
            Quote::read(2, 1, 1, rifle, 14787, false).unwrap().projected,
            5855
        );
        assert_eq!(
            Quote::read(6, 1, 1, rifle, 9000, false).unwrap().projected,
            68
        );
        assert_eq!(
            Quote::read(2, 3, 8, unit_price(15, 0x011a, false).unwrap(), 250, false)
                .unwrap()
                .projected,
            220
        );
    }

    #[test]
    fn quote_expires_before_debit_or_equip_can_apply_the_price_twice() {
        for phase in 0..=10 {
            let q = Quote::read(phase, 2, 8, 300, 2601, false);
            assert_eq!(
                q.map(|v| v.projected),
                matches!(phase, 1 | 2 | 4..=6).then_some(2001)
            );
        }
        assert_eq!(
            Quote::read(2, 0, 2, 800, 2001, false).unwrap().projected,
            2001
        );
        assert_eq!(
            Quote::read(6, 1, 15, 5, 2601, true).unwrap().projected,
            2606
        );
        assert!(Quote::read(2, 3, 2, 800, 2001, false).is_none());
        assert!(Quote::read(2, 2, 2, u32::MAX, 1, false).is_none());
        assert!(Quote::read(2, 1, 1, 300, 299, false).is_none());
    }

    #[test]
    fn ledger_hits_follow_the_raised_row_and_stepper() {
        use crate::{controls::Intent, ui::Ui};
        use zakuro_core::services::hid::PadState as Pad;
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut page = Shop {
            tag: "shop_list",
            title: "Items",
            start: 1,
            row: 9,
            count: 11,
            items: vec![
                Item {
                    name: "Test".into(),
                    id: 1,
                    record: 0,
                    have: 3,
                    power: None,
                    gun_range: None,
                    armor: None,
                    price: 15,
                    new: false,
                    promotion: false,
                    icon: 1,
                    worn: false
                };
                10
            ],
            ..Default::default()
        };
        let at = |ui: &Ui, x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
        ui.update(&View::Shop(page.clone()), 1, None);
        // The last row is raised over the one before it.
        assert_eq!(at(&ui, 800., 420.), Some(Intent::Move(10)));
        assert_eq!(at(&ui, 800., 390.), Some(Intent::Move(9)));
        assert_eq!(at(&ui, 1190., 420.), Some(Intent::Move(10)));
        assert_eq!(at(&ui, 1204., 420.), None);
        page.tag = "shop_open";
        page.quote = Quote::read(1, 1, 15, 5, 2601, true);
        ui.update(&View::Shop(page.clone()), 2, None);
        assert_eq!(at(&ui, 1179., 367.), None);
        assert_eq!(at(&ui, 1179., 404.), None);
        page.tag = "shop_quantity";
        page.quote = Quote::read(2, 0, 15, 5, 2601, true);
        ui.update(&View::Shop(page.clone()), 3, None);
        assert_eq!(at(&ui, 800., 420.), None);
        assert_eq!(at(&ui, 1179., 367.), Some(Intent::Key(Pad::UP)));
        assert_eq!(at(&ui, 1179., 404.), Some(Intent::Key(Pad::DOWN)));
        page.tag = "shop_message";
        page.quote = None;
        ui.update(&View::Shop(page.clone()), 4, None);
        assert_eq!(at(&ui, 1179., 367.), None);
        assert_eq!(at(&ui, 1179., 404.), None);

        page.tag = "equipment";
        page.equipment = true;
        page.title = "Gun";
        for item in &mut page.items {
            item.power = Some(116);
            item.gun_range = Some(("All", "1".into()));
        }
        page.equipped = page.items.first().cloned();
        page.equipped.as_mut().unwrap().power = Some(80);
        ui.update(&View::Shop(page.clone()), 5, None);
        // The piece being worn, the columns' names, and then the list.
        assert_eq!(at(&ui, 21., 305.), None);
        assert_eq!(at(&ui, 21., 336.), None);
        assert_eq!(at(&ui, 21., 355.), Some(Intent::Move(1)));
        assert_eq!(at(&ui, 11., 569.), None);
        assert_eq!(at(&ui, 11., 570.), Some(Intent::Move(10)));
        assert_eq!(at(&ui, 668., 580.), None);
        assert_eq!(at(&ui, 667., 580.), Some(Intent::Move(10)));
        assert_eq!(at(&ui, 516., 605.), Some(Intent::Move(10)));
        assert_eq!(at(&ui, 516., 606.), None);
        // Nothing lies in the way of the light, which is painted by itself:
        // once it has gone all the way along, the page is as it was.
        for (n, len) in [10, 4].into_iter().enumerate() {
            page.items.truncate(len);
            page.items.iter_mut().for_each(|i| i.worn = true);
            page.row = len - 1;
            let view = View::Shop(page.clone());
            let start = 1000 * (n as u64 + 1);
            let mut run = |ticks: std::ops::RangeInclusive<u64>| {
                for tick in ticks {
                    ui.inspect(start + tick, &view, false, Pad::empty());
                    ui.update(&view, start + tick, None);
                }
                ui.layer().data().to_vec()
            };
            let first = run(0..=40);
            assert!(run(41..=80) != first);
            assert!(run(81..=122) == first);
            let mut again = Ui::new(None, 1.6).unwrap();
            again.inspect(start + 40, &view, false, Pad::empty());
            again.update(&view, start + 40, None);
            assert!(again.layer().data() == &first[..]);
        }
        page.equipment = false;
        page.fitting = true;
        page.row = 0;
        page.items.truncate(9);
        page.tag = "shop_quantity";
        page.quote = Quote::read(2, 1, 2, 800, 2001, false);
        ui.update(&View::Shop(page.clone()), 6, None);
        assert_eq!(at(&ui, 230., 311.), None);
        assert_eq!(at(&ui, 230., 350.), None);
        assert_eq!(at(&ui, 490., 350.), None);
        assert_eq!(at(&ui, 335., 389.), None);
        assert_eq!(at(&ui, 562., 389.), None);
        assert_eq!(at(&ui, 610., 300.), Some(Intent::Key(Pad::UP)));
        assert_eq!(at(&ui, 610., 345.), Some(Intent::Key(Pad::DOWN)));
        page.tag = "shop_buy";
        // The quote survives, but the old stepper is no longer interactive.
        page.menu = Some(Menu {
            caption: "Purchase",
            rows: vec!["Yes".into(), "No".into()],
            row: 0,
        });
        // Still coming in, it takes no click.
        page.keys.clear();
        ui.update(&View::Shop(page.clone()), 7, None);
        assert_eq!(at(&ui, 230., 415.), None);
        page.keys = vec![Action(Pad::A, "OK")];
        ui.update(&View::Shop(page), 8, None);
        assert_eq!(at(&ui, 230., 350.), None);
        assert_eq!(at(&ui, 610., 300.), None);
        assert_eq!(at(&ui, 610., 345.), None);
        assert_eq!(at(&ui, 230., 415.), Some(Intent::Move(0)));
        assert_eq!(at(&ui, 230., 450.), Some(Intent::Move(1)));
    }

    #[test]
    fn every_appraised_relic_keeps_its_own_item_and_count() {
        use zakuro_core::memory::{MemoryRegion, MemoryState, Permission};
        const W: u32 = 0x08000000;
        let mut m = Memory::new(false, 0x0400_0000);
        let block = m.phys.allocate(MemoryRegion::Application, 0xa000).unwrap();
        m.map(W, block.addr, 0xa000, Permission::RW, MemoryState::Private);
        // Gold Ore, Aquamarine and Sapphire, as Q lists them.
        let list = [0x042f, 1454, 1, 0x0430, 1459, 1, 0x0430, 1460, 2u16];
        let bytes: Vec<u8> = list.iter().flat_map(|v| v.to_le_bytes()).collect();
        m.write_bytes(W + 0x9d1c, &bytes);
        let read = [0, 1, 2].map(|i| appraised(&m, W, i));
        assert_eq!(read, [Some((1454, 1)), Some((1459, 1)), Some((1460, 2))]);

        let mut rows = |visible: u32, row: u32, start: u32, count| {
            for (at, v) in [(0x9cc8, visible), (0x9cd8, row), (0x9cdc, start)] {
                m.write_bytes(W + at, &v.to_le_bytes());
            }
            appraisal_rows(&m, W, count)
        };
        assert_eq!(rows(3, 2, 0, 3), Some((0, 3, 2)));
        assert_eq!(rows(10, 9, 2, 12), Some((2, 10, 9)));
        for (visible, row, start, count) in
            [(0, 0, 0, 3), (3, 3, 0, 3), (10, 0, 3, 12), (4, 0, 0, 3)]
        {
            assert_eq!(rows(visible, row, start, count), None);
        }
    }

    #[test]
    fn the_raised_relic_takes_the_clicks_it_covers() {
        use crate::{controls::Intent, ui::Ui};
        let relic = |name: &str| Item {
            name: name.into(),
            id: 1454,
            record: 0,
            have: 1,
            power: None,
            gun_range: None,
            armor: None,
            price: 85,
            new: false,
            promotion: false,
            icon: 1,
            worn: false,
        };
        let page = Shop {
            tag: "shop_appraise",
            start: 4,
            row: 1,
            count: 9,
            items: ["Gold Ore", "Topaz", "Amethyst"].map(relic).into(),
            ..Default::default()
        };
        let mut ui = Ui::new(None, 1.6).unwrap();
        ui.update(&View::Shop(page), 1, None);
        let at = |y: f32| ui.hit((900. / 1280., y / 720.), false);
        // Rows start at 163 and are 27 apart. The raised one reaches past both ends.
        assert_eq!(at(170.), Some(Intent::Move(4)));
        for y in [184., 200., 219.] {
            assert_eq!(at(y), Some(Intent::Move(5)));
        }
        assert_eq!(at(230.), Some(Intent::Move(6)));
        assert_eq!(at(260.), None);
    }

    #[test]
    fn the_number_box_takes_its_arrows_and_the_list_its_rows() {
        use crate::{controls::Intent, ui::Ui};
        use zakuro_core::services::hid::PadState as Pad;
        let ware = |name: &str| Item {
            name: name.into(),
            id: 61,
            record: 0,
            have: 0,
            power: Some(67),
            gun_range: None,
            armor: None,
            price: 800,
            new: true,
            promotion: true,
            icon: 1,
            worn: false,
        };
        let mut page = Shop {
            tag: "shop_list",
            title: "Sword",
            fitting: true,
            money: 1844,
            start: 2,
            row: 1,
            count: 5,
            items: ["Sharp Sword", "Dies Irae", "Cursed Lance"]
                .map(ware)
                .into(),
            equipped: Some(ware("Samurai Sword")),
            ..Default::default()
        };
        let mut ui = Ui::new(None, 1.6).unwrap();
        ui.update(&View::Shop(page.clone()), 1, None);
        // Rows start at 342 and are 28 apart. The raised one reaches past both ends.
        let at = |ui: &Ui, y: f32| ui.hit((610. / 1280., y / 720.), false);
        assert_eq!(at(&ui, 355.), Some(Intent::Move(2)));
        for y in [366., 385., 401.] {
            assert_eq!(at(&ui, y), Some(Intent::Move(3)));
        }
        assert_eq!(at(&ui, 415.), Some(Intent::Move(4)));
        assert_eq!(at(&ui, 435.), None);

        page.tag = "shop_quantity";
        page.quote = Quote::read(2, 1, 2, 800, 1844, false);
        ui.update(&View::Shop(page), 2, None);
        // The box hangs over the raised row, and the list no longer moves.
        assert_eq!(at(&ui, 325.), Some(Intent::Key(Pad::UP)));
        assert_eq!(at(&ui, 370.), Some(Intent::Key(Pad::DOWN)));
        assert_eq!(at(&ui, 420.), None);
    }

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
        page.quote = Quote::read(2, 0, 15, 5, 2601, true);
        assert_eq!(page.movement(2), None);
        page.tag = "shop_sell";
        page.quote = None;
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
