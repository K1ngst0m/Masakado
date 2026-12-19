use super::*;
impl Ui {
    pub(super) fn skills(&mut self, v: &crate::camp::Skills) {
        self.heading("Skill", v.macca);
        self.detail_window();
        let (caster, _) = &v.list[v.row];
        self.align([22, 548, 490, 40], PAPER, 30., &caster.name, 0.);
        self.align(
            [525, 548, 214, 40],
            GOLD,
            28.,
            &format!("{} / {}", v.start + v.row + 1, v.count),
            1.,
        );
        for active in [false, true] {
            for (i, (owner, entry)) in v
                .list
                .iter()
                .enumerate()
                .filter(|(i, _)| (*i == v.row) == active)
            {
                let dy = if active { 4 } else { 0 };
                let x = 762 - dy * 3;
                let y = 80 + 46 * i as i32 - dy;
                let h = 42 + 2 * dy;
                self.plate([x, y, 78, h], active);
                self.art.eye(
                    &mut self.canvas,
                    owner.species,
                    [x + 6, y + h / 2 - 16, 64, 32],
                    1.,
                );
                self.move_row(entry, [x + 80, y, 409 + 3 * dy, h], active);
                if v.sort.is_none() {
                    self.hits
                        .push(([x, y, 489 + 3 * dy, h], Intent::Move(v.start + i)));
                }
            }
        }
        if let Some(row) = v.sort {
            self.rect([744, 64, 514, 528], INK, 145);
            self.plate([819, 131, 370, 394], false);
            self.text([820, 132, 368, 46], GOLD, 33., "Sort");
            for (i, label) in [
                "Skill Type",
                "Owner",
                "MP Cost",
                "Effect",
                "Range",
                "Alphabetic",
            ]
            .iter()
            .enumerate()
            {
                self.row(
                    [825, 181 + 56 * i as i32, 358, 53],
                    label,
                    i == row,
                    31.,
                    Some(Intent::Move(i)),
                );
            }
        }
        self.camp_help(&v.help, &v.keys);
    }
}
