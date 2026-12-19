use super::*;
impl Ui {
    pub(super) fn sheet_label(&mut self, title: &str, right: &str) {
        self.rect([0, 216, 520, 504], 0x09080a, 255);
        self.rect([0, 216, 520, 31], 0xffa400, 255);
        self.align([6, 215, 283, 32], INK, 25., title, 0.);
        self.align([287, 215, 226, 32], INK, 24., right, 1.);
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
        self.iv_name([10, 221, 226, 22], 0xffaf00, "Skill", 0.);
        self.silver_paper([0, 247, 520, 365]);
        self.scroll_track([492, 255, 24, 349], v.start, v.list.len(), v.count);
        for active in [false, true] {
            for (i, skill) in v
                .list
                .iter()
                .enumerate()
                .filter(|(i, _)| (*i == v.row) == active)
            {
                let grow = (self.motion.lift(i) * 3.).round() as i32;
                let y = 249 + 33 * i as i32 - grow;
                let h = 32 + 2 * grow;
                let x = 11 - 3 * grow;
                self.rect([x, y, 67, h], if active { 0 } else { INK }, 255);
                self.unit_eye(&skill.caster, [x + 3, y + h / 2 - 15, 60, 30]);
                self.move_ink(
                    &skill.entry,
                    [x + 67, y, 490 - x - 67, h],
                    active,
                    v.patients.dim(skill),
                );
                if active {
                    self.rect([x, y + h - 3, 67, 3], 0xc3080a, 255);
                }
                if skill.rank > 0 {
                    let plate = [x + 89, y + h / 2, 22, 15];
                    self.rect(plate, 0, 212);
                    self.iv_number(plate, 0xa6ff00, &format!("+{}", skill.rank), 0.);
                }
                if v.sort.is_none() && !v.keys.is_empty() {
                    self.hits
                        .push(([x, y, 490 - x, h], Intent::Move(v.start + i)));
                }
            }
        }
        if let Some(row) = v.sort {
            self.sheet_sort(
                &[
                    "Skill Type",
                    "Owner",
                    "MP Cost",
                    "Effect",
                    "Range",
                    "Alphabetic",
                ],
                row,
            );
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
