use super::*;
impl Ui {
    pub(super) fn sheet_label(&mut self, title: &str) {
        self.rect([0, 216, 520, 504], 0, 255);
        self.iv_name([0, 221, 520, 22], 0xffaf00, title, 0.5);
        self.silver_paper([0, 247, 520, 365]);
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
        if v.list.is_empty() && !v.have {
            self.rect([57, 405, 406, 48], 0, 255);
            self.rect([59, 407, 402, 44], 0xffffff, 255);
            self.rect([61, 409, 398, 40], 0, 255);
            self.iv_text(
                [69, 416, 382, 26],
                0xffffff,
                "No skills are available.",
                0.5,
            );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_page_shows_its_notice_and_has_no_rows_to_click() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        let page = crate::camp::Skills {
            have: false,
            future: Vec::new(),
            list: Vec::new(),
            patients: Default::default(),
            row: 0,
            start: 0,
            count: 0,
            sort: None,
            keys: vec![Action(Pad::B, "Back")],
            help: String::new(),
            macca: 300,
        };
        ui.update(&View::Skills(page), 1, None);
        assert!(!ui.hits.iter().any(|h| matches!(h.1, Intent::Move(_))));
        // White lettering inside the black box.
        let zoom = ui.canvas.width() as f32 / 1280.;
        let at = |v: i32| (v as f32 * zoom) as u32;
        let lit = (at(416)..at(442))
            .flat_map(|y| (at(69)..at(451)).map(move |x| (x, y)))
            .filter(|&(x, y)| ui.canvas.pixel(x, y).is_some_and(|p| p.red() > 200))
            .count();
        assert!(lit > 100, "{lit}");
    }
}
