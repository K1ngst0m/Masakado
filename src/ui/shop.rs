use super::*;

// Derive every numeric cell from the stationary right edge. A selected row
// extends to the left, without moving its numbers or the comparison above it.
#[derive(Clone, Copy)]
struct Columns {
    width: i32,
    stat: i32,
    change: i32,
    value: i32,
}

impl Columns {
    fn for_shop(v: &crate::shop::Shop) -> Self {
        let fitting = v.fitting || v.equipment;
        let guns = v.items.iter().any(|i| i.gun_range.is_some());
        // Swords in Equip already use the last value field for the change.
        // Gun target/hits and shop prices need an independent column.
        let compare = fitting
            && v.equipped.as_ref().is_some_and(|e| e.power.is_some())
            && (!v.equipment || guns);
        Self {
            width: if fitting { 648 } else { 498 },
            stat: if fitting { 96 } else { 66 },
            change: if compare { 90 } else { 0 },
            value: if fitting { 146 } else { 120 },
        }
    }

    fn stat_left(self, right: i32) -> i32 {
        right - 69 - self.value - self.change - self.stat
    }
}

fn change(value: u32, equipped: u32) -> String {
    match i64::from(value) - i64::from(equipped) {
        0 => "0".into(),
        delta => format!("{delta:+}"),
    }
}

impl Ui {
    fn shop_quantity(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        quote: crate::shop::Quote,
        editable: bool,
    ) {
        self.rect([x, y, width, 59], INK, 249);
        let offset = (width - 520) / 2;
        self.iv_text([x + 12, y + 15, 176, 30], PAPER, "Quantity", 0.);
        self.iv_number(
            [x + offset + 305, y + 11, 107, 36],
            PAPER,
            &format!("{}/{}", quote.amount, quote.limit),
            0.5,
        );
        if editable {
            for (dx, icon, key) in [(202, "−", Pad::DOWN), (425, "+", Pad::UP)] {
                let b = [x + offset + dx, y + 4, 85, 51];
                self.rect(b, 0xffa600, 255);
                self.text(b, INK, 36., icon);
                self.hits.push((b, Intent::Key(key)));
            }
        }
    }
    fn shop_help(&mut self, x: i32, y: i32, width: i32, lines: &[String; 2]) {
        let count = if !lines[1].is_empty() {
            2
        } else if !lines[0].is_empty() {
            1
        } else {
            return;
        };
        let height = 7 + count * 28;
        self.silver_paper([x, y, width, height]);
        self.rect([x + 6, y, 3, height - 1], 0xffa400, 255);
        for (j, line) in lines.iter().take(count as usize).enumerate() {
            self.iv_text(
                [x + 16, y + 4 + j as i32 * 28, width - 29, 26],
                0x151515,
                line,
                0.,
            );
        }
    }

    fn shop_menu(&mut self, m: &crate::shop::Menu, x: i32, y: i32, step: i32) {
        self.rect(
            [x - 4, y - 4, 430, 44 + m.rows.len() as i32 * step],
            INK,
            245,
        );
        self.rect([x, y, 422, 36], 0xffa400, 255);
        self.text([x, y, 422, 36], INK, 28., m.caption);
        for (i, s) in m.rows.iter().enumerate() {
            self.destination(
                [x, y + 36 + i as i32 * step, 422, step],
                s,
                i,
                i == m.row,
                true,
            );
        }
    }

    // A raised row extends left. Prices, comparison values and quantities
    // stay anchored to the same columns through the transaction.
    fn shop_line(
        &mut self,
        b: Box2,
        item: &crate::shop::Item,
        cols: Columns,
        active: bool,
        page: &crate::shop::Shop,
        summary: bool,
    ) {
        let equipment = page.equipment;
        let equipped = page.equipped.as_ref().filter(|_| !summary);
        let [x, y, w, h] = b;
        let r = x + w;
        let stat_x = cols.stat_left(r);
        let value_x = r - 69 - cols.value;
        let top = y + (h - 24) / 2;
        let foreground = if active { 0xffffff } else { 0x131313 };
        if active {
            self.rect(b, 0, 255);
            self.rect([x, y + h - 2, w, 2], 0xe1000a, 255);
        } else {
            if summary {
                self.rect(b, 0xff9c00, 255);
            } else {
                self.rect([x, y + h - 1, w, 1], 0xffffff, 218);
                self.rect([x, y + h - 2, w, 1], 0x363636, 90);
            }
            if item.power.is_some() {
                self.rect([stat_x, y, cols.stat, h], 0, 29);
            }
            self.rect([r - 69, y, 69, h], 0, 29);
        }
        let badge = if item.new {
            self.art.sprite(
                &mut self.canvas,
                "quest",
                0,
                151,
                [x - 2, top + 3, 55, 18],
                1.,
            );
            self.art
                .sprite(&mut self.canvas, "quest", 0, 150, [x, top + 4, 45, 16], 1.);
            54
        } else if item.worn {
            self.iv_name(
                [x + 3, top + 1, 20, 22],
                if active { LIME } else { 0x006836 },
                "E",
                0.5,
            );
            25
        } else {
            6
        };
        self.art.sprite(
            &mut self.canvas,
            "icon",
            1,
            item.icon,
            [x + badge, top, 24, 24],
            1.,
        );
        let left = x + badge + 27;
        let end = if item.power.is_some() {
            stat_x - 4
        } else {
            value_x - 1
        };
        self.iv_name([left, top + 1, end - left, 22], foreground, &item.name, 0.);
        let color = |v: u32, base: Option<u32>| match v.cmp(&base.unwrap_or(v)) {
            std::cmp::Ordering::Less => {
                if active {
                    0xff4838
                } else {
                    0xe20000
                }
            }
            std::cmp::Ordering::Greater => {
                if active {
                    0x85ff00
                } else {
                    0x008132
                }
            }
            _ => foreground,
        };
        let armor = equipment && item.armor.is_some();
        let stat = |v: &crate::shop::Item| {
            if armor {
                v.armor.map(|a| u32::from(a[0]))
            } else {
                v.power
            }
        };
        let current = equipped.and_then(stat);
        let number_h = if page.fitting || equipment {
            (h - 3).clamp(21, 29)
        } else {
            24
        };
        let number_top = y + (h - number_h) / 2;
        if let Some(n) = stat(item) {
            self.iv_number(
                [stat_x + 6, number_top, cols.stat - 12, number_h],
                color(n, current),
                &n.to_string(),
                1.,
            );
            if let Some(base) = current.filter(|_| cols.change != 0) {
                // Compare the two weapon records. The top Gun readout is
                // IV's live total and includes the equipped ammunition.
                self.iv_number(
                    [
                        stat_x + cols.stat + 6,
                        number_top,
                        cols.change - 12,
                        number_h,
                    ],
                    color(n, current),
                    &change(n, base),
                    1.,
                );
            }
        }
        let amount = [value_x + 6, top, cols.value - 14, 24];
        if let Some((scope, hits)) = item.gun_range.as_ref().filter(|_| equipment) {
            self.iv_name(
                [value_x + 2, top + 1, cols.value - 48, 22],
                foreground,
                scope,
                0.5,
            );
            self.iv_number([r - 113, top, 42, 24], foreground, hits, 0.5);
        } else if let Some([_, mp]) = item.armor.filter(|_| armor) {
            self.iv_number(
                amount,
                color(
                    mp.into(),
                    equipped.and_then(|v| v.armor).map(|a| a[1].into()),
                ),
                &mp.to_string(),
                1.,
            );
        } else if !summary {
            if equipment {
                if let (Some(power), Some(base)) = (item.power, current) {
                    self.iv_number(
                        [value_x + 6, number_top, cols.value - 14, number_h],
                        color(power, current),
                        &change(power, base),
                        1.,
                    );
                }
            } else {
                let amount = if item.promotion && !page.sale {
                    // Keep the price right aligned even when NEW and SALE coexist.
                    let bx = value_x + 2;
                    let by = top + 3;
                    if self
                        .art
                        .sprite(&mut self.canvas, "shop", 0, 148, [bx, by, 55, 18], 1.)
                    {
                        self.art.sprite(
                            &mut self.canvas,
                            "shop",
                            0,
                            150,
                            [bx + 1, by + 1, 53, 16],
                            1.,
                        );
                        self.art.sprite(
                            &mut self.canvas,
                            "shop",
                            0,
                            147,
                            [bx + 10, by + 3, 40, 12],
                            1.,
                        );
                    } else {
                        self.rect([bx, by, 55, 18], 0xef1821, 255);
                        self.iv_name([bx, by, 55, 18], PAPER, "SALE", 0.5);
                    }
                    [value_x + 59, top, cols.value - 67, 24]
                } else {
                    amount
                };
                self.iv_number(
                    amount,
                    if active { 0xffffff } else { 0x444444 },
                    &item.price.to_string(),
                    1.,
                );
            }
        }
        self.iv_number(
            [r - 65, top, 59, 24],
            if active { 0xffb000 } else { 0x774300 },
            &item.have.to_string(),
            1.,
        );
    }

    pub(super) fn shop(&mut self, v: &crate::shop::Shop) {
        let fitting = v.fitting || v.equipment;
        let x = if fitting { 20 } else { 730 };
        let mut y = if fitting {
            crate::shop::FITTING_TOP
        } else {
            117
        };
        if v.tag == "shop_home" {
            if let Some(m) = &v.menu {
                let step = (216 / m.rows.len().max(1) as i32).min(48);
                self.shop_menu(m, x + 44, y + 8, step);
                let help = y + 52 + m.rows.len() as i32 * step;
                self.shop_help(x + 40, help, 430, &v.help);
            }
            self.actions_at(&v.keys, 1250, 451);
            return;
        }
        let message = v.message();
        let edit = v.quote.is_some() || message || v.tag == "shop_quantity";
        let sort = matches!(v.tag, "shop_sort" | "equipment_sort");
        let appraisal = v.tag == "shop_appraise";
        let armor = v.equipment && v.items.first().is_some_and(|i| i.armor.is_some());
        let stat = match v.title {
            _ if armor => "HP",
            "Head" | "Upper Body" | "Lower Body" => "HP",
            "Accessory" => "MP",
            _ if v.items.iter().any(|i| i.power.is_some()) => "Power",
            _ => "",
        };
        let value = if armor {
            "MP"
        } else if v.equipment && v.items.iter().any(|i| i.gun_range.is_some()) {
            "Target Hits"
        } else if v.equipment {
            "Change"
        } else if appraisal {
            "Result"
        } else if v.sale {
            "Value"
        } else {
            "Price"
        };
        let cols = Columns::for_shop(v);
        let width = cols.width;
        let span = width + 22;
        let right = x + width;
        let summary = v.equipped.as_ref().filter(|_| !edit);
        self.rect([x, y, span, 28], 0, 255);
        if let Some(q) = v.quote {
            if message {
                self.iv_name([x + 6, y + 3, 118, 22], 0xffa400, "Quantity", 0.);
                self.iv_number(
                    [x + 126, y + 2, 92, 24],
                    PAPER,
                    &format!("{}/{}", q.amount, q.limit),
                    0.5,
                );
            } else {
                self.iv_name([x + 6, y + 3, 210, 22], 0xffa400, v.title, 0.);
            }
            let label = if v.sale {
                "After sale"
            } else {
                "After purchase"
            };
            self.iv_name([x + span - 302, y + 3, 170, 22], 0xffa400, label, 1.);
            self.iv_number(
                [x + span - 126, y + 2, 118, 24],
                PAPER,
                &q.projected.to_string(),
                1.,
            );
        } else {
            self.iv_name([x + 3, y + 3, span - 30, 22], 0xffa400, v.title, 0.5);
            if v.count > v.items.len() {
                self.iv_number(
                    [x + span - 135, y + 2, 130, 24],
                    0xffffff,
                    &format!("{}/{}", v.start + v.row + 1, v.count),
                    1.,
                );
            }
        }
        y += 28;
        if let Some(item) = summary {
            self.shop_line([x, y, width, 36], item, cols, false, v, true);
            for dy in 0..36 {
                self.rect([right, y + dy, 22, 1], 0, 255);
                self.rect([right, y + dy, 21 - dy / 2, 1], 0xff9c00, 255);
            }
            y += 36;
        }
        let stat_x = cols.stat_left(right);
        let stat = match (stat, v.title) {
            ("Power", "Gun" | "Bullet" | "Bullets") => "Base Power",
            _ => stat,
        };
        self.rect([x, y, span, 27], 0, 255);
        for (l, w, label) in [
            (x + 6, 115, "Name"),
            (stat_x, cols.stat, stat),
            (stat_x + cols.stat, cols.change, "Change"),
            (right - 69 - cols.value, cols.value, value),
            (right - 69, 69, "Have"),
        ] {
            if w == 0 {
                continue;
            }
            self.iv_name([l, y + 2, w, 22], 0xffaa00, label, 0.5);
        }
        y += 27;
        let bottom = if fitting { 606 } else { 426 };
        let len = if edit { 1 } else { v.items.len().max(1) as i32 };
        let step = if edit {
            40
        } else {
            ((bottom - y) / len).clamp(1, 39)
        };
        let base = y;
        let height = if edit { step } else { bottom - y };
        self.silver_paper([x - 6, base - 1, span + 12, height + 3]);
        if !edit {
            self.scroll_track(
                [right, base + 3, 22, height - 6],
                v.start,
                v.items.len(),
                v.count,
            );
        }
        for (n, item) in v.items.iter().enumerate() {
            if edit && n != v.row {
                continue;
            }
            let active = n == v.row && !sort && !message && !appraisal;
            let lift = if active { 10 } else { 0 };
            let b = [x - lift, y, width + lift, step];
            self.shop_line(b, item, cols, active, v, false);
            if matches!(v.tag, "shop_list" | "equipment") {
                self.hits.push((b, Intent::Move(n + v.start)));
            }
            y += step;
        }
        // Continue the column bands through unoccupied rows, without
        // extending the row targets or inventing empty records.
        while y < base + height {
            let h = step.min(base + height - y);
            if !stat.is_empty() {
                self.rect([stat_x, y, cols.stat, h], 0, 29);
            }
            self.rect([right - 69, y, 69, h], 0, 29);
            if h > 1 {
                self.rect([x, y + h - 1, width, 1], 0xffffff, 218);
                self.rect([x, y + h - 2, width, 1], 0x363636, 90);
            }
            y += h;
        }
        y = base + height;
        if let Some(quote) = v.quote.filter(|_| !message) {
            self.shop_quantity(x, y + 4, span, quote, v.tag == "shop_quantity");
            y += 68;
        }
        if let Some(menu) = &v.menu {
            let top = if sort { base + 4 } else { y + 8 };
            let step = if sort {
                41
            } else if fitting {
                42
            } else {
                49
            };
            self.rect([x - 14, base, span + 16, y - base], INK, 104);
            self.shop_menu(menu, x + (width - 410) / 2, top, step);
            y = top + 36 + step * menu.rows.len() as i32;
        }
        if !message {
            let help = if fitting {
                y.min(607) + 3
            } else {
                y.min(430) + 2
            };
            if !sort {
                self.shop_help(x - 6, help, span + 12, &v.help);
            }
            let action_y = if fitting {
                (help + 64).min(676)
            } else {
                (help + 64).min(491)
            };
            if v.tag == "shop_quantity" && v.quote.is_some_and(|q| q.amount > 0) {
                let mut keys = v.keys.clone();
                if let Some(action) = keys.iter_mut().find(|a| a.0 == Pad::A && a.1 == "OK") {
                    action.1 = if v.sale { "Sell" } else { "Buy" };
                }
                self.actions_at(&keys, x + span, action_y);
            } else {
                self.actions_at(&v.keys, x + span, action_y);
            }
        } else {
            self.actions_at(&v.keys, x + span, 440);
        }
    }
}
