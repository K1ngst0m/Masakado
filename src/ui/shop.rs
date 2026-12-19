use super::*;

impl Ui {
    // Keep the merchant's lines, model and live transaction total visible.
    // The top-screen balance changes corners between shops.
    fn shop_header(&mut self, title: &str, balance: u32) {
        self.canvas
            .data_mut()
            .copy_from_slice(self.panel.backdrop.data());
        self.detail_window();
        self.rect([20, 42, 1238, 54], 0x070b0d, 245);
        self.rect([20, 94, 1238, 2], 0xffa800, 255);
        self.align([35, 42, 490, 50], GOLD, 35., title, 0.);
        self.align(
            [964, 42, 277, 50],
            PAPER,
            32.,
            &format!("Macca    {balance}"),
            1.,
        );
    }

    fn shop_quantity(&mut self, qty: u32, editable: bool) {
        let y = 464;
        self.plate([755, y, 499, 74], true);
        self.align([771, y + 9, 180, 55], PAPER, 30., "Quantity", 0.);
        self.text([1037, y + 6, 107, 62], LIME, 37., &qty.to_string());
        if editable {
            for (x, icon, key) in [(953, "−", Pad::DOWN), (1150, "+", Pad::UP)] {
                let b = [x, y + 8, 79, 58];
                self.plate(b, false);
                self.text(b, PAPER, 37., icon);
                self.hits.push((b, Intent::Key(key)));
            }
        }
    }

    fn shop_menu(&mut self, labels: &[String], selected: usize, title: &str) {
        let step = (380 / labels.len().max(1) as i32).min(58);
        let h = step * labels.len() as i32;
        let y = 326 - h / 2;
        self.rect([750, 107, 514, 439], INK, 184);
        self.plate([791, y - 44, 427, h + 52], false);
        self.rect([794, y - 41, 421, 38], 0xe6a732, 255);
        self.text([794, y - 41, 421, 38], INK, 30., title);
        for (i, s) in labels.iter().enumerate() {
            let active = selected == i;
            let raise = if active { 12 } else { 0 };
            let b = [798 - raise, y + step * i as i32, 413 + raise, step - 2];
            self.plate(b, active);
            self.align(
                [b[0] + 16, b[1], b[2] - 32, b[3]],
                if active { LIME } else { PAPER },
                32.,
                s,
                0.,
            );
            self.hits.push((b, Intent::Move(i)));
        }
    }

    fn shop_columns(&mut self, y: i32, stat: &str, value: &str) {
        self.rect([755, y, 500, 34], 0xe6a732, 255);
        self.align([765, y, 189, 34], INK, 26., "Name", 0.);
        if !stat.is_empty() {
            self.text([988, y, 78, 34], INK, 24., stat);
        }
        self.align([1065, y, 108, 34], INK, 25., value, 1.);
        self.align([1173, y, 77, 34], INK, 25., "Have", 1.);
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
        self.plate(b, active);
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
            self.text([x + 6, y, 25, h], LIME, 22., "E");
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
            if active { LIME } else { PAPER },
            28.,
            &item.name,
            0.,
        );
        if let Some((value, base)) = power {
            let color = match value.cmp(&base) {
                std::cmp::Ordering::Less => 0xff8b75,
                std::cmp::Ordering::Greater => 0x93f975,
                _ => PAPER,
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
        self.shop_header(v.title, v.money);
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
        let mut y = 110;
        if let Some(i) = &v.equipped {
            self.shop_line([755, y, 500, 41], i, None, false, v.equipment);
            self.rect([755, y, 5, 41], GOLD, 255);
            y += 45;
        }
        if !v.items.is_empty() {
            self.shop_columns(y, stat, value);
            y += 38;
            let step =
                ((if v.qty.is_some() { 455 } else { 543 }) - y) / v.items.len().max(1) as i32;
            let step = step.min(47);
            for active in [false, true] {
                for (n, i) in v
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(n, _)| (*n == v.row) == active)
                {
                    let raised = if active { 9 } else { 0 };
                    let b = [755 - raised, y + n as i32 * step, 500 + raised, step - 2];
                    self.shop_line(b, i, Some(current), active, v.equipment);
                    if matches!(v.tag, "shop_list" | "equipment") {
                        self.hits.push((b, Intent::Move(n + v.start)));
                    }
                }
            }
            if v.count > v.items.len() {
                self.text(
                    [549, 46, 170, 44],
                    GOLD,
                    26.,
                    &format!("{} / {}", v.start + v.row + 1, v.count),
                );
            }
        }
        if let Some(qty) = v.qty {
            self.shop_quantity(qty, v.tag == "shop_quantity");
        }
        if let Some(menu) = &v.menu {
            self.shop_menu(&menu.rows, menu.row, menu.caption);
        }
        self.travel_help([20, 562, 1238, 77], &v.help);
        self.actions_at(&v.keys, 1258, 654);
    }
}
