use super::*;
impl Ui {
    fn result_label(&mut self, index: u16, b: Box2, fallback: &str, color: u32) {
        if !self
            .art
            .sprite(&mut self.canvas, "levelupresult", 0, index, b, 1.)
        {
            self.iv_text(b, color, fallback, 0.5);
        }
    }

    pub(super) fn level(&mut self, v: &crate::pages::Level) {
        let width = 1280 - (184 * self.viewport[1] + 120) / 240;
        let center = width / 2;
        self.rect([0, 216, width, 504], 0, 255);
        self.rect([0, 216, width, 36], 0xffa400, 255);
        self.result_label(133, [center - 180, 222, 188, 24], "Remaining", 0);
        self.iv_number(
            [center + 40, 222, 100, 24],
            0,
            &format!("{} / {}", v.left, v.total),
            0.5,
        );
        self.art
            .sprite(&mut self.canvas, "commonbg", 0, 0, [0, 252, width, 420], 1.);
        for (j, label) in ["HP", "MP"].into_iter().enumerate() {
            let y = 256 + 39 * j as i32;
            self.rect([0, y, width, 36], 0, 218);
            self.rect([0, y, center - 94, 36], 0x8cdd19, 230);
            self.result_label(143 + j as u16, [center - 178, y + 4, 52, 28], label, 0);
            self.iv_number(
                [center - 85, y + 6, 86, 24],
                0xffffff,
                &v.old[j + 5].to_string(),
                1.,
            );
            self.result_label(163, [center + 9, y + 10, 14, 16], ">", LIME);
            self.iv_number(
                [center + 74, y + 6, 82, 24],
                0xaaff42,
                &v.new[j + 5].to_string(),
                1.,
            );
        }
        // Draw the raised row last so the entire painted edge belongs to it.
        for j in (0..5).filter(|i| *i != v.row).chain([v.row]) {
            let selected = j == v.row;
            let grow = if selected {
                (self.motion.lift(j) * 4.).round() as i32
            } else {
                0
            };
            let cy = 368 + 53 * j as i32;
            let area = [0, cy - 24 - grow, width, 48 + 2 * grow];
            let changed = v.old[j] != v.new[j];
            let color = if selected { 0xb2ff40 } else { 0x222222 };
            if selected {
                self.rect([0, area[1] - 2, width, area[3] + 4], 0x8fdf29, 255);
                self.rect(area, 0, 255);
            } else {
                self.rect(area, 0xffffff, 205);
            }
            self.result_label(
                if selected { 170 } else { 158 } + j as u16,
                [center - 166, cy - 16, 32, 32],
                ["St", "Dx", "Ma", "Ag", "Lu"][j],
                color,
            );
            self.iv_number(
                [center - 85, cy - 12, 86, 24],
                if selected { 0xffffff } else { color },
                &v.old[j].to_string(),
                1.,
            );
            self.result_label(
                if changed || selected { 163 } else { 164 },
                [center + 9, cy - 8, 14, 16],
                ">",
                color,
            );
            self.iv_number(
                [center + 79, cy - 12, 70, 24],
                if changed && !selected {
                    0x326700
                } else {
                    color
                },
                &v.new[j].to_string(),
                0.5,
            );
            self.hits.push((area, Intent::Stat(j, Pad::empty())));
            for (x, dir, index) in [
                (center + 52, Pad::LEFT, 279),
                (center + 178, Pad::RIGHT, 278),
            ] {
                self.result_label(
                    if selected { index } else { index | 0x8000 },
                    [x - 6, cy - 12, 12, 24],
                    if dir == Pad::LEFT { "<" } else { ">" },
                    color,
                );
                self.hits
                    .push(([x - 30, area[1], 60, area[3]], Intent::Stat(j, dir)));
            }
        }
        self.art
            .sprite(&mut self.canvas, "common", 0, 0, [0, 612, width, 60], 1.);
        for (i, line) in v.help.iter().enumerate() {
            self.iv_text([10, 614 + 28 * i as i32, width - 20, 27], 0, line, 0.);
        }
        self.actions_at(&v.keys, width - 5, 676);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Controls;
    use zakuro_core::services::hid::InputState;
    #[test]
    fn stat_arrow_moves_before_edit_and_never_confirms() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut v = crate::pages::Level {
            help: Default::default(),
            keys: vec![],
            row: 0,
            left: 5,
            total: 5,
            old: [7; 7],
            new: [7; 7],
        };
        let mut ctl = Controls::default();
        let start = View::Level(v.clone());
        ui.update(&start, 1, None);
        let hit = |x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
        assert_eq!(hit(510., 277.), None);
        assert_eq!(hit(510., 311.), None);
        let add = hit(510., 421.);
        assert_eq!(add, Some(Intent::Stat(1, Pad::RIGHT)));
        let mut input = InputState::default();
        ctl.apply(&start, &mut input, add);
        assert_eq!(input.buttons, Pad::DOWN);
        v.row = 1;
        for t in 1..=9 {
            input = InputState::default();
            ctl.apply(&View::Level(v.clone()), &mut input, None);
            assert!(!input.buttons.contains(Pad::A));
            if t == 9 {
                assert_eq!(input.buttons, Pad::RIGHT);
            }
        }
        v.left = 0;
        let same = View::Level(v.clone());
        for intent in [add, hit(386., 421.), hit(172., 421.)] {
            input = InputState::default();
            ctl.apply(&same, &mut input, intent);
            assert!(input.buttons.is_empty());
        }
        v.new[1] += 1;
        ctl.apply(&View::Level(v), &mut input, hit(386., 421.));
        assert_eq!(input.buttons, Pad::LEFT);
        ui.update(&View::Actions(vec![Action(Pad::A, "OK")]), 2, None);
        assert!(ui.hit((510. / 1280., 421. / 720.), false).is_none());
    }
}
