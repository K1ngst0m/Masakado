use super::*;
use crate::book::Book;
impl Ui {
    pub(super) fn book(&mut self, v: &Book) {
        self.canvas
            .data_mut()
            .copy_from_slice(self.panel.backdrop.data());
        self.detail_window();
        self.rect([20, 48, 1238, 45], 0x090b0e, 240);
        self.rect([20, 92, 1238, 3], 0xffa800, 255);
        self.align([35, 48, 655, 44], GOLD, 35., v.title, 0.);
        self.align(
            [768, 48, 198, 44],
            PAPER,
            27.,
            &format!("{} / {}", v.start + v.row + 1, v.count),
            0.,
        );
        self.align(
            [967, 48, 280, 44],
            GOLD,
            31.,
            &format!("Macca    {}", v.money),
            1.,
        );
        self.rect([766, 110, 492, 34], 0xe6a732, 255);
        self.align(
            [781, 110, 305, 34],
            INK,
            26.,
            "Level      Race      Name",
            0.,
        );
        self.align([1082, 110, 171, 34], INK, 26., "Summon Cost", 1.);
        for (i, entry) in v.rows.iter().enumerate() {
            let y = 146 + i as i32 * 40;
            let d = &entry.demon;
            let active = i == v.row;
            let enabled = v.movement(v.start + i).is_some() && v.menu.is_empty();
            let shift = if enabled {
                (self.motion.lift(i) * 13.).round() as i32
            } else {
                0
            };
            let b = [767 - shift, y, 491 + shift, 39];
            self.plate(b, active);
            if enabled {
                self.hits.push((b, Intent::Move(v.start + i)));
            }
            self.art
                .eye(&mut self.canvas, d.id, [773 - shift, y + 4, 62, 31], 1.);
            self.text(
                [836 - shift, y, 51 + shift, 39],
                GOLD,
                26.,
                &d.level.to_string(),
            );
            self.align(
                [887, y, 104, 39],
                if active { LIME } else { PAPER },
                24.,
                &d.race,
                0.,
            );
            self.align(
                [993, y, 157, 39],
                if active { LIME } else { PAPER },
                27.,
                &d.name,
                0.,
            );
            let color = match entry.price {
                Some(p) if p > entry.old => LIME,
                Some(p) if p < entry.old => 0xff9886,
                _ => PAPER,
            };
            self.align(
                [1152, y, 101, 39],
                color,
                27.,
                &entry.price.map_or("—".into(), |p| p.to_string()),
                1.,
            );
        }
        if !v.menu.is_empty() {
            self.rect([754, 108, 510, 440], INK, 184);
            let h = (350 / v.menu.len() as i32).min(56);
            let y = 336 - h * v.menu.len() as i32 / 2;
            self.plate([822, y - 45, 383, h * v.menu.len() as i32 + 52], false);
            self.text([822, y - 45, 383, 44], GOLD, 30., v.caption);
            for (i, name) in v.menu.iter().enumerate() {
                let b = [830, y + i as i32 * h, 367, h - 2];
                self.plate(b, i == v.focus);
                self.text(b, if i == v.focus { LIME } else { PAPER }, 30., name);
                self.hits.push((b, Intent::Move(i)));
            }
        }
        self.travel_help([20, 563, 1238, 76], &v.help);
        self.actions_at(&v.keys, 1258, 654);
    }
}
