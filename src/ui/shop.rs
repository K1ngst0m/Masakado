use super::*;

impl Ui {
    fn shop_quantity(&mut self, x: i32, y: i32, qty: u32, editable: bool) {
        self.rect([x, y, 520, 59], INK, 249);
        self.align([x + 6, y, 187, 59], PAPER, 29., "Quantity", 0.);
        self.text([x + 305, y, 107, 59], LIME, 37., &qty.to_string());
        if editable {
            for (dx, icon, key) in [(202, "−", Pad::DOWN), (425, "+", Pad::UP)] {
                let b = [x + dx, y + 4, 85, 51];
                self.rect(b, 0xffa600, 255);
                self.text(b, INK, 36., icon);
                self.hits.push((b, Intent::Key(key)));
            }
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

    fn shop_line(
        &mut self,
        b: Box2,
        item: &crate::shop::Item,
        current: Option<u32>,
        active: bool,
        equipment: bool,
    ) {
        let [x, y, w, h] = b;
        self.rect(b, if active { 0x070608 } else { 0xece9eb }, 250);
        if active {
            self.rect([x, y, 4, h], LIME, 255);
        } else {
            self.art
                .sprite(&mut self.canvas, "partypanel", 2, 0, b, 0.11);
        }
        self.rect(
            [x + w - 189, y, 189, h],
            0x111014,
            if active { 230 } else { 211 },
        );
        let power = if equipment && item.armor.is_some() {
            item.armor.map(|v| (u32::from(v[0]), u32::from(v[0])))
        } else {
            item.power.map(|p| (p, current.unwrap_or(p)))
        };
        let left = if item.new {
            self.rect([x + 8, y + (h - 24) / 2, 48, 24], 0xb40b08, 255);
            self.text([x + 7, y + (h - 24) / 2, 50, 24], 0xffef4a, 21., "NEW");
            x + 60
        } else if item.worn {
            self.text(
                [x + 6, y, 25, h],
                if active { LIME } else { 0x006836 },
                22.,
                "E",
            );
            x + 31
        } else {
            x + 10
        };
        let side = (h - 4).min(26);
        self.art.sprite(
            &mut self.canvas,
            "icon",
            1,
            item.icon,
            [left, y + (h - side) / 2, side, side],
            1.,
        );
        let left = left + side;
        let right = x + w;
        let edge = if power.is_some() {
            right - 267
        } else {
            right - 190
        };
        self.align(
            [left, y, edge - left, h],
            if active { LIME } else { INK },
            28.,
            &item.name,
            0.,
        );
        if let Some((value, base)) = power {
            let color = match value.cmp(&base) {
                std::cmp::Ordering::Less => {
                    if active {
                        0xff8b75
                    } else {
                        0xa31504
                    }
                }
                std::cmp::Ordering::Greater => {
                    if active {
                        LIME
                    } else {
                        0x006836
                    }
                }
                _ => {
                    if active {
                        PAPER
                    } else {
                        INK
                    }
                }
            };
            self.text([right - 267, y, 78, h], color, 26., &value.to_string());
        }
        if equipment {
            let value = if let Some([_, mp]) = item.armor {
                mp.to_string()
            } else if let (Some(power), Some(base)) = (item.power, current) {
                format!("{:+}", i64::from(power) - i64::from(base))
            } else {
                String::new()
            };
            self.align([right - 190, y, 108, h], GOLD, 27., &value, 1.);
        } else if current.is_some() {
            let value = item.price;
            self.align([right - 190, y, 108, h], GOLD, 27., &value.to_string(), 1.);
        }
        self.rect([right - 80, y + 4, 1, h - 8], 0x65716c, 250);
        self.align(
            [right - 80, y, 75, h],
            PAPER,
            26.,
            &item.have.to_string(),
            1.,
        );
    }

    pub(super) fn shop(&mut self, v: &crate::shop::Shop) {
        let fitting = v.fitting || v.equipment;
        let x = if fitting { 20 } else { 730 };
        let mut y = if fitting { 207 } else { 117 };
        if v.tag == "shop_home" {
            if let Some(m) = &v.menu {
                self.shop_menu(m, x + 44, y + 8, 48);
            }
            self.actions_at(&v.keys, 1250, 451);
            return;
        }
        let message = matches!(
            v.tag,
            "shop_buy" | "shop_sell" | "shop_equip" | "shop_message"
        );
        let edit = v.qty.is_some() || message;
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
        } else if v.equipment {
            "Change"
        } else if appraisal {
            "Result"
        } else if v.sale {
            "Value"
        } else {
            "Price"
        };
        let current = v
            .equipped
            .as_ref()
            .and_then(|i| i.power)
            .unwrap_or_default();
        let stat_col = x + 520 - 267;
        self.rect([x, y, 520, 32], 0xffa400, 255);
        self.align([x + 3, y, 142, 32], INK, 25., v.title, 0.);
        if v.count > v.items.len() {
            self.align(
                [x + 145, y, 104, 32],
                INK,
                23.,
                &format!("{} / {}", v.start + v.row + 1, v.count),
                1.,
            );
        }
        self.text([stat_col, y, 78, 32], INK, 22., stat);
        self.align([stat_col + 78, y, 108, 32], INK, 23., value, 1.);
        self.align([stat_col + 186, y, 75, 32], INK, 23., "Have", 1.);
        y += 32;
        if let Some(item) = v.equipped.as_ref().filter(|_| !edit) {
            self.shop_line([x, y, 520, 35], item, None, false, v.equipment);
            self.rect([x, y, 5, 35], 0xffa400, 255);
            y += 36;
        }
        let bottom = if fitting { 606 } else { 426 };
        let len = if edit { 1 } else { v.items.len().max(1) as i32 };
        let step = if edit {
            48
        } else {
            ((bottom - y) / len).min(44)
        };
        let base = y;
        for (n, i) in v.items.iter().enumerate() {
            if edit && n != v.row {
                continue;
            }
            let active = n == v.row && !sort && !message && !appraisal;
            let lift = if active { 12 } else { 0 };
            let b = [x - lift, y, 520 + lift, step - 1];
            self.shop_line(b, i, Some(current), active, v.equipment);
            if matches!(v.tag, "shop_list" | "equipment") {
                self.hits.push((b, Intent::Move(n + v.start)));
            }
            y += step;
        }
        if let Some(qty) = v.qty {
            self.shop_quantity(x, y + 4, qty, v.tag == "shop_quantity");
            y += 68;
        }
        if let Some(menu) = &v.menu {
            let top = if sort { base + 4 } else { y + 8 };
            let step = if sort { 41 } else { 49 };
            self.rect([x - 14, base, 536, y - base], INK, 104);
            self.shop_menu(menu, x + 44, top, step);
            y = top + 36 + step * menu.rows.len() as i32;
        }
        if !message {
            let help = if fitting {
                y.min(607) + 3
            } else {
                y.min(430) + 2
            };
            if !sort && v.help.iter().any(|l| !l.is_empty()) {
                self.rect([x, help, 520, 62], 0x060609, 240);
                self.rect([x, help, 3, 62], 0xffa400, 255);
                for (j, line) in v.help.iter().enumerate() {
                    self.align([x + 6, help + j as i32 * 30, 508, 30], PAPER, 25., line, 0.);
                }
            }
            let action_y = if fitting {
                (help + 64).min(676)
            } else {
                (help + 64).min(491)
            };
            if v.tag == "shop_quantity" && v.qty.is_some_and(|n| n > 0) {
                let mut keys = v.keys.clone();
                if let Some(action) = keys.iter_mut().find(|a| a.0 == Pad::A && a.1 == "OK") {
                    action.1 = if v.sale { "Sell" } else { "Buy" };
                }
                self.actions_at(&keys, x + 520, action_y);
            } else {
                self.actions_at(&v.keys, x + 520, action_y);
            }
        } else {
            self.actions_at(&v.keys, x + 520, 440);
        }
    }
}
