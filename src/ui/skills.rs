use super::*;
impl Ui {
    pub(super) fn sheet_label(&mut self, title: &str) {
        self.rect([0, 216, 520, 504], 0x09080a, 255);
        self.rect([0, 216, 520, 31], 0xffa400, 255);
        self.align([6, 215, 283, 32], INK, 25., title, 0.);
    }
    pub(super) fn sheet_sort(&mut self, labels: &[&str], row: usize) {
        self.rect([0, 247, 520, 367], INK, 168);
        let top = 442 - labels.len() as i32 * 24;
        self.rect([60, top - 35, 400, 35], 0xffa400, 255);
        self.text([60, top - 35, 400, 35], INK, 27., "Sort");
        for (i, label) in labels.iter().enumerate() {
            self.destination([60, top + 48 * i as i32, 400, 48], label, i, i == row, true);
        }
    }
    pub(super) fn sheet_footer(&mut self, lines: &[String; 2], keys: &[Action]) {
        self.art
            .sprite(&mut self.canvas, "common", 0, 0, [0, 612, 520, 60], 1.);
        for (i, s) in lines.iter().enumerate() {
            self.iv_text([7, 614 + 28 * i as i32, 506, 27], 0, s, 0.);
        }
        self.actions_at(keys, 515, 676);
    }
    pub(super) fn skills(&mut self, v: &crate::camp::Skills) {
        self.rect([0, 216, 520, 504], 0, 255);
        self.iv_name(
            [0, 221, 520, 22],
            0xffaf00,
            if v.have { "SKILLS" } else { "Skill" },
            0.5,
        );
        self.silver_paper([0, 247, 520, 365]);
        let demon = v.have && v.list.first().is_some_and(|s| s.caster.species != 0);
        let (eye, step, right) = if v.have {
            (0, if demon { 36 } else { 45 }, 510)
        } else {
            self.scroll_track([492, 255, 24, 349], v.start, v.list.len(), v.count);
            (67, 33, 490)
        };
        if demon {
            self.rect([0, 538, 520, 26], 0xffa400, 255);
            self.iv_name([0, 540, 520, 22], 0, "Learnable Skills", 0.5);
            self.art
                .sprite(&mut self.canvas, "common", 0, 0, [0, 564, 520, 38], 1.);
            if v.future.is_empty() {
                self.iv_name([16, 572, 480, 22], 0, "None", 0.);
            }
            for (i, icon) in v.future.iter().enumerate() {
                let x = 9 + 64 * i as i32;
                if let Some(icon) = icon {
                    self.art
                        .sprite(&mut self.canvas, "icon", 1, *icon, [x, 569, 28, 28], 1.);
                }
                self.iv_text([x + 31, 569, 24, 28], 0, "?", 0.5);
            }
        }
        for active in [false, true] {
            for (i, skill) in v
                .list
                .iter()
                .enumerate()
                .filter(|(i, _)| (*i == v.row) == active)
            {
                let grow = (self.motion.lift(i) * 3.).round() as i32;
                let y = 249 + step * i as i32 - grow;
                let h = step - 1 + 2 * grow;
                let x = 11 - 3 * grow;
                if !v.have {
                    self.rect([x, y, eye, h], if active { 0 } else { INK }, 255);
                    self.unit_eye(&skill.caster, [x + 3, y + h / 2 - 15, 60, 30]);
                }
                self.move_ink(
                    &skill.entry,
                    [x + eye, y, right - x - eye, h],
                    active,
                    v.patients.dim(skill),
                );
                if active && !v.have {
                    self.rect([x, y + h - 3, eye, 3], 0xc3080a, 255);
                }
                if v.sort.is_none() && !v.keys.is_empty() {
                    self.hits
                        .push(([x, y, right - x, h], Intent::Move(v.start + i)));
                }
            }
        }
        if let Some(row) = v.sort {
            self.sheet_sort(&crate::camp::Skills::SORT_LABELS, row);
        }
        let mut lines = v.help.lines();
        self.sheet_footer(
            &[
                lines.next().unwrap_or_default().into(),
                lines.next().unwrap_or_default().into(),
            ],
            &v.keys,
        );
    }
}
