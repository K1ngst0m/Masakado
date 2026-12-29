use super::*;
impl Ui {
    pub(super) fn sheet_label(&mut self, title: &str) {
        self.page(glass::SHEET);
        self.rect([0, 216, 520, 31], 0, 255);
        self.iv_name([0, 221, 520, 22], 0xffa000, title, 0.5);
        self.glass([0, 247, 520, 365]);
    }

    pub(super) fn learnable(&mut self, future: &[Option<u16>]) {
        self.rect([0, 538, 520, 26], 0xffa400, 255);
        self.iv_name([0, 540, 520, 22], 0, "Learnable Skills", 0.5);
        self.art
            .sprite(&mut self.canvas, "common", 0, 0, [0, 564, 520, 38], 1.);
        if future.is_empty() {
            self.iv_name([16, 572, 480, 22], 0, "None", 0.);
        }
        for (i, icon) in future.iter().enumerate() {
            let x = 9 + 64 * i as i32;
            if let Some(icon) = icon {
                self.art
                    .sprite(&mut self.canvas, "icon", 1, *icon, [x, 569, 28, 28], 1.);
            }
            self.iv_text([x + 31, 569, 24, 28], 0, "?", 0.5);
        }
    }

    pub(super) fn sheet_sort(&mut self, labels: &[&str], row: usize) {
        self.sort_over([0, 247, 520, 367], labels, row);
    }
    pub(super) fn sort_over(&mut self, area: Box2, labels: &[&str], row: usize) {
        self.rect(area, INK, 168);
        let [x, y, w, h] = area;
        let rows = labels.len().max(1) as i32;
        let step = 48.min((h - 43) / rows);
        let x = x + (w - 400) / 2;
        let top = y + h / 2 + 12 - rows * step / 2;
        self.rect([x, top - 35, 400, 35], 0xffa400, 255);
        self.text([x, top - 35, 400, 35], INK, 27., "Sort");
        for (i, label) in labels.iter().enumerate() {
            let area = [x, top + step * i as i32, 400, step];
            self.destination(area, label, i, i == row, true);
        }
    }
    pub(super) fn sheet_footer(&mut self, lines: &[String; 2], keys: &[Action]) {
        self.footer_at(520, true, lines, keys);
    }
    /// The same with the backdrop on either side, like the cards above it.
    pub(super) fn roster_footer(&mut self, lines: &[String; 2], keys: &[Action]) {
        self.footer_at(520, false, lines, keys);
    }
    pub(super) fn gear_footer(&mut self, wide: i32, lines: &[String; 2], keys: &[Action]) {
        self.footer_at(wide, true, lines, keys);
    }
    /// Under a sheet the box has the sheet's last line above it. With the
    /// backdrop behind them its sides show some of that.
    fn footer_at(&mut self, wide: i32, sheet: bool, lines: &[String; 2], keys: &[Action]) {
        self.footer_box(wide, sheet, lines);
        self.footer_keys(wide, keys);
    }
    pub(super) fn footer_box(&mut self, wide: i32, sheet: bool, lines: &[String; 2]) {
        let bare = self.bare.is_some();
        let (side, indent) = match wide {
            _ if !bare => (0, 9),
            520 => (6, 16),
            _ => (9, 21),
        };
        self.help_paper([side, 612, wide - 2 * side, 60]);
        if sheet {
            self.rect([0, 612, wide, 3], 0x262626, 235);
        }
        for (i, s) in lines.iter().enumerate() {
            let x = side + indent;
            self.iv_text(
                [x, 616 + 26 * i as i32, wide - 7 - side - x, 26],
                0x201e20,
                s,
                0.,
            );
        }
    }
    /// In frames only where the backdrop is behind them.
    pub(super) fn footer_keys(&mut self, wide: i32, keys: &[Action]) {
        self.framed = self.bare.is_some().then_some(0);
        self.actions_at(keys, wide - 5, 676);
        self.framed = None;
    }
    pub(super) fn skills(&mut self, v: &crate::camp::Skills) {
        if self.turn_skills(v) {
            return;
        }
        self.skills_body(v);
        if let Some(row) = v.sort {
            self.sheet_sort(&crate::camp::Skills::SORT_LABELS, row);
        }
        self.all_keys = true;
        self.sheet_footer(&v.said(), &v.keys);
        self.all_keys = false;
    }

    pub(super) fn skills_body(&mut self, v: &crate::camp::Skills) {
        self.sheet_label(if v.have { "SKILLS" } else { "Skill" });
        let demon = v.have && v.list.first().is_some_and(|s| s.caster.species != 0);
        let (eye, step, right) = if v.have {
            (0, if demon { 36 } else { 45 }, 510)
        } else {
            self.scroll_track([492, 255, 24, 349], v.start, v.list.len(), v.count);
            (67, 33, 490)
        };
        if demon {
            self.learnable(&v.future);
        }
        self.rules(
            [14, 249, right - 14],
            step,
            if demon { 8 } else { 360 / step },
        );
        for active in [false, true] {
            for (i, skill) in v
                .list
                .iter()
                .enumerate()
                .filter(|(i, _)| (*i == v.row) == active)
            {
                let lift = if active { 4 } else { 0 };
                let y = 249 + step * i as i32;
                let x = if active { 7 } else { 14 };
                let area = [x, y - lift, right - x, step + 2 * lift];
                if active {
                    self.lit_bar(area);
                }
                if !v.have {
                    let mid = y + step / 2 - if active { 3 } else { 0 };
                    self.unit_eye(&skill.caster, [x + 3, mid - 15, 60, 30]);
                }
                let color = match (v.patients.dim(skill), active) {
                    (true, true) => 0x9a9a9a,
                    (true, false) => 0x606060,
                    (_, true) => 0xffffff,
                    _ => 0,
                };
                self.sheet_row(
                    &skill.entry,
                    [x + eye, area[1], right - x - eye, area[3]],
                    active,
                    color,
                );
                if v.sort.is_none() && !v.keys.is_empty() {
                    self.hits.push((area, Intent::Move(v.start + i)));
                }
            }
        }
        if v.sort.is_some() {
            self.edge = None;
        }
    }
}

impl crate::camp::Skills {
    /// What the box below says of the skill the cursor is on.
    pub(super) fn said(&self) -> [String; 2] {
        let mut lines = self.help.lines();
        std::array::from_fn(|_| lines.next().unwrap_or_default().into())
    }
}
