use super::*;
impl Ui {
    pub(super) fn sheet_label(&mut self, title: &str) {
        self.sheet_page();
        self.sheet_head();
        self.iv_title([0, 221, 520, 22], 0xffa000, title);
        self.sheet_paper(glass::FOOT);
    }

    pub(super) fn learnable(&mut self, future: &[Option<u16>]) {
        let top = glass::FOOT - 64;
        self.rect([0, top, 520, 26], 0xffa400, 255);
        self.iv_title([0, top + 2, 520, 22], 0, "Learnable Skills");
        if future.is_empty() {
            self.iv_name([16, top + 34, 480, 22], 0, "None", 0.);
        }
        for (i, icon) in future.iter().enumerate() {
            let x = 9 + 64 * i as i32;
            if let Some(icon) = icon {
                self.art.sprite(
                    &mut self.canvas,
                    "icon",
                    1,
                    *icon,
                    [x, top + 31, 28, 28],
                    1.,
                );
            }
            self.iv_text([x + 31, top + 31, 24, 28], 0, "?", 0.5);
        }
    }

    pub(super) fn sheet_sort(&mut self, labels: &[&str], row: usize) {
        self.sort_over([0, 247, 520, glass::FOOT - 247], labels, row);
    }
    pub(super) fn sort_over(&mut self, area: Box2, labels: &[&str], row: usize) {
        let [x, y, w, _] = area;
        self.sort_box(area, [x + w / 2, y + 33, 260, 33], labels, row, true);
    }
    /// The box over a list as the lower screen has it: its middle, its top,
    /// how wide it is at least, and the height of a row, which takes 16 of
    /// the guest's lines.
    pub(super) fn sort_box(
        &mut self,
        shade: Box2,
        [mid, head, least, step]: Box2,
        labels: &[&str],
        row: usize,
        live: bool,
    ) {
        // For lengths as they are on the smallest rows, which are 33 tall.
        let fit = |n: i32| (n * step + 16) / 33;
        let gap = fit(2);
        let widest = labels
            .iter()
            .filter_map(|s| self.iv_font.text_width(s, fit(32)))
            .max();
        let wide = (widest.unwrap_or(0) + fit(28)).clamp(least, shade[2] - fit(24));
        let x = mid - wide / 2;
        // The title is a thin plate, and the list shows below it.
        let title = fit(21);
        let top = head + fit(27);
        // The rows drop in one after another, and the bar comes last.
        let level = self.popups.menu.level(true, popup::Popups::UNFOLD);
        let settled = level >= (2 * labels.len() as u32 + 6).min(popup::Popups::UNFOLD);
        let level = level as f32;
        let shown = |y: f32| popup::dropped(level, top as f32, step as f32, labels.len(), y);
        let dark = (154. * (level / 4.).min(1.)) as u8;
        // What Mido found is in two parts, with the scene between them.
        if self.foot.is_some() || matches!(self.previous, View::Mido(_)) {
            self.darken(shade, dark);
        } else {
            self.rect(shade, 0, dark);
        }
        let rows = step * labels.len() as i32;
        let all = [
            x - fit(12),
            head,
            wide + fit(24),
            top - head + rows + fit(14),
        ];
        self.popup(all, 0., shown, |ui| {
            // Every plate has its shadow below it and to the right.
            ui.rect([x + gap, head + gap, wide, title], 0x212421, 255);
            ui.rect([x, head, wide, title], 0xf79600, 255);
            // The title is the one bold line.
            for by in [0, 1] {
                ui.iv_name([x + by, head - 1, wide, fit(23)], 0, "Sort", 0.5);
            }
            let on = |i: usize| settled && i == row;
            for (i, label) in labels.iter().enumerate().filter(|(i, _)| !on(*i)) {
                let y = top + step * i as i32;
                ui.rect([x + gap, y + gap, wide, step - gap], 0x212421, 255);
                ui.rect([x, y, wide, step - gap], 0xdedfde, 255);
                for line in 0..8 {
                    let [from, to] = [2 * line, 2 * line + 1].map(|n| n * step / 16);
                    let to = to.min(step - gap);
                    ui.rect([x, y + from, wide, to - from], 0xe7e3e7, 255);
                }
                ui.iv_text([x, y + fit(5), wide, fit(26)], 0, label, 0.5);
                if settled && live {
                    ui.hits.push(([x, y, wide, step], Intent::Move(i)));
                }
            }
            if let Some(label) = labels.get(row).filter(|_| settled) {
                let y = top + step * row as i32;
                let bar = [x - fit(6), y - fit(6), wide + fit(12), fit(45)];
                ui.edged_bar(bar, shop::Glint::SORT);
                ui.iv_text([x, y - fit(1), wide, fit(32)], 0xffffff, label, 0.5);
                if live {
                    ui.hits.push((bar, Intent::Move(row)));
                }
            }
        });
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
        // A page on its way in has nothing to say yet. On its way out it
        // still has the box.
        let empty = self.foot.is_some()
            && !matches!(self.previous, View::RosterExit { .. })
            && keys.is_empty()
            && lines.iter().all(String::is_empty);
        if sheet || !empty {
            self.footer_box(wide, sheet, lines);
        }
        self.footer_keys(wide, keys);
    }
    pub(super) fn footer_box(&mut self, wide: i32, sheet: bool, lines: &[String; 2]) {
        let (indent, top) = if self.foot.is_some() {
            self.band_paper(wide);
            (17, glass::FOOT)
        } else {
            self.help_paper([0, 612, wide, 60]);
            (9, 612)
        };
        if sheet {
            self.rect([0, top, wide, 3], 0x262626, 235);
        }
        for (i, s) in lines.iter().enumerate() {
            self.iv_text(
                [indent, top + 4 + 26 * i as i32, wide - 7 - indent, 26],
                0x201e20,
                s,
                0.,
            );
        }
    }
    /// On the band of a page that is on the scene.
    pub(super) fn footer_keys(&mut self, wide: i32, keys: &[Action]) {
        // The lower screen always has Back and OK among them.
        let all = std::mem::replace(&mut self.all_keys, true);
        if self.foot.is_some() {
            self.band_keys(wide, keys);
        } else {
            self.actions_at(keys, wide - 5, 676);
        }
        self.all_keys = all;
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
            (0, if demon { 35 } else { 43 }, 510)
        } else {
            self.scroll_track([492, 255, 24, 335], v.start, v.list.len(), v.count);
            (67, 31, 490)
        };
        if demon {
            self.learnable(&v.future);
        }
        self.rules(
            [14, 249, right - 14],
            step,
            if demon { 8 } else { 346 / step },
        );
        // No row is raised behind the box that sorts them.
        let up = v.sort.is_none().then_some(v.row);
        for active in [false, true] {
            for (i, skill) in v
                .list
                .iter()
                .enumerate()
                .filter(|(i, _)| (Some(*i) == up) == active)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn page(row: usize, sort: Option<usize>) -> crate::camp::Skills {
        let skill = crate::camp::FieldSkill::sample(1, "Zan", 5);
        crate::camp::Skills {
            have: false,
            future: Vec::new(),
            list: vec![skill; 11],
            patients: Default::default(),
            row,
            start: 0,
            count: 11,
            sort,
            keys: vec![Action(Pad::B, "Back"), Action(Pad::A, "OK")],
            help: String::new(),
            macca: 300,
        }
    }

    #[test]
    fn only_the_chosen_sort_row_is_raised_whatever_the_list_behind_is_on() {
        for zoom in [1., 2.] {
            let mut ui = Ui::new(None, 16. / 9.).unwrap();
            ui.density(zoom);
            let mut tick = 0;
            let mut show = |ui: &mut Ui, cursor, sort| {
                // The box unfolds, and its light goes on moving.
                for _ in 0..20 {
                    tick += 1;
                    let view = View::Skills(page(cursor, Some(sort)));
                    ui.animation[0] |= ui.popups.sample(&view, tick);
                    ui.update(&view, tick, None);
                }
                for i in 0..6 {
                    let tone = |x: i32| {
                        let at = |v: i32| (v as f32 * zoom) as u32;
                        let p = ui.canvas.pixel(at(x), at(320 + 33 * i as i32));
                        p.unwrap().red()
                    };
                    // Black on the bar and light on a plate. No plate may
                    // stand out to the left, over the dimmed list.
                    let (beside, inside) = (tone(126), tone(134));
                    if i == sort {
                        assert_eq!([beside, inside], [0; 2], "{cursor} {sort}");
                    } else {
                        assert!(beside < 160 && inside > 200, "{cursor} {sort} {i}");
                    }
                }
            };
            for cursor in 0..11 {
                show(&mut ui, cursor, 0);
            }
            for sort in 0..6 {
                show(&mut ui, 1, sort);
                let y = (320 + 33 * sort as i32) as f32 / 720.;
                assert_eq!(ui.hit((260. / 1280., y), false), Some(Intent::Move(sort)));
            }
        }
    }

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
