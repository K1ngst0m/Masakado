use super::*;
use crate::pages::Lesson;

// Match the four display ticks between IV's results update and scanout.
// Only the counter is delayed. The action strip always belongs to this tick.
#[derive(Default)]
pub(super) struct Award {
    queue: Option<[u32; 4]>,
    visible: u32,
}
impl Award {
    pub(super) fn sample(&mut self, view: &View, frame: u64) -> bool {
        let View::AppAward(points, _) = view else {
            self.queue = None;
            return false;
        };
        let row = self.queue.get_or_insert([*points; 4]);
        let next = std::mem::replace(&mut row[frame as usize % 4], *points);
        std::mem::replace(&mut self.visible, next) != next
    }
}

#[test]
fn award_follows_the_results_counter_and_resets_after_exit() {
    let mut award = Award::default();
    for frame in 0..=8 {
        award.sample(
            &View::AppAward(if frame < 3 { 76 } else { 77 }, vec![]),
            frame,
        );
        assert_eq!(award.visible, if frame < 7 { 76 } else { 77 });
    }
    award.sample(&View::Hidden, 9);
    award.sample(&View::AppAward(86, vec![]), 10);
    assert_eq!(award.visible, 86);
}

impl Ui {
    fn result_label(&mut self, index: u16, b: Box2, fallback: &str, color: u32) {
        if !self
            .art
            .sprite(&mut self.canvas, "levelupresult", 0, index, b, 1.)
        {
            self.iv_text(b, color, fallback, 0.5);
        }
    }

    pub(super) fn app_award(&mut self, keys: &[Action]) {
        let x = 508;
        let h = self.viewport[1];
        let y = (720 - h) / 2 + h * 20 / 240 - 19;
        self.rect([x, y, 304, 39], 0xffa400, 255);
        self.result_label(198, [x + 12, y + 4, 236, 32], "App Points", 0);
        self.rect([x + 204, y + 2, 98, 35], 0xffffff, 255);
        self.iv_number(
            [x + 208, y + 7, 85, 24],
            0,
            &self.award.visible.to_string(),
            1.,
        );
        self.actions(keys);
    }

    pub(super) fn review(
        &mut self,
        v: &crate::pages::Level,
        answers: Option<&(Vec<String>, usize)>,
    ) {
        let band @ [_, y, w, h] = self.review_band();
        let side = w - 256;
        self.rect(band, 0, 255);
        for (i, label) in ["St", "Dx", "Ma", "Ag", "Lu"].into_iter().enumerate() {
            let top = y + i as i32 * h / 5;
            let bottom = y + (i as i32 + 1) * h / 5;
            let cy = (top + bottom) / 2;
            let changed = v.new[i] != v.old[i];
            let color = if changed { 0xb2ff40 } else { 0x222222 };
            if !changed {
                self.rect([0, top, side, bottom - top - 2], 0xffffff, 233);
            }
            self.result_label(
                if changed { 170 } else { 158 } + i as u16,
                [14, cy - 14, 28, 28],
                label,
                color,
            );
            self.iv_number([62, cy - 12, 72, 24], color, &v.old[i].to_string(), 1.);
            self.result_label(
                if changed { 163 } else { 164 },
                [151, cy - 8, 14, 16],
                ">",
                color,
            );
            self.iv_number([186, cy - 12, 72, 24], color, &v.new[i].to_string(), 1.);
            if changed {
                self.iv_name(
                    [side - 117, cy - 11, 88, 22],
                    color,
                    &format!("+{}", v.new[i].saturating_sub(v.old[i])),
                    1.,
                );
            }
        }
        self.rect([side + 2, y, 254, 42], 0xffa400, 255);
        self.result_label(133, [side + 7, y + 10, 137, 22], "Remaining", 0);
        self.iv_number(
            [side + 150, y + 9, 94, 24],
            0,
            &format!("{} / {}", v.left, v.total),
            0.5,
        );
        if let Some((rows, row)) = answers {
            let labels = rows.iter().map(|s| vec![s.as_str()]).collect::<Vec<_>>();
            self.answer_rows(&labels, *row, [side + 20, y + 53, 228, (h - 65) / 2], false);
        } else {
            for (j, label) in ["HP", "MP"].into_iter().enumerate() {
                let base = y + 42 + (2 * j as i32 + 1) * (h - 42) / 4;
                self.rect([side + 2, base - 20, 72, 40], 0x8cdd19, 255);
                self.result_label(143 + j as u16, [side + 10, base - 14, 52, 28], label, 0);
                self.iv_number(
                    [side + 80, base - 12, 68, 24],
                    0xffffff,
                    &v.old[5 + j].to_string(),
                    1.,
                );
                self.result_label(163, [side + 154, base - 8, 14, 16], ">", LIME);
                self.iv_number(
                    [side + 171, base - 12, 76, 24],
                    LIME,
                    &v.new[5 + j].to_string(),
                    1.,
                );
            }
        }
        self.actions(&v.keys);
    }
    pub(super) fn level(&mut self, v: &crate::pages::Level) {
        let width = self.growth_width();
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
            if let Some(gain) = v.new[j].checked_sub(v.old[j]).filter(|&n| n > 0) {
                self.iv_name(
                    [width - 100, cy - 11, 74, 22],
                    if selected { color } else { 0x326700 },
                    &format!("+{gain}"),
                    1.,
                );
            }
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

impl Ui {
    pub(super) fn lesson(&mut self, v: &Lesson) {
        if v.stage == 17 {
            self.whisper(v);
            return;
        }
        let sheet = scene::growth_sheet(&self.previous);
        // Before the reveal the teacher speaks over a centred bust.
        // Anchor a single list outside the nameplate on the right. The
        // preceding stat sheet has a shallower two-column space instead.
        let [x, y, width, height] = if sheet {
            self.lesson_band()
        } else {
            let width = self.skill_column_width(116);
            [1262 - width, 31, width, 423]
        };
        let foot = y + height - 60;
        let left = if sheet { 254 } else { width };
        let band = if sheet { y + 108 } else { foot - 86 };
        if !sheet {
            self.mido_header(x, y, width, "Skills", &v.teacher);
        }
        self.rect([x, band, left, 26], 0xffa400, 255);
        self.iv_name([x, band + 2, left, 22], 0, "Learnable Skills", 0.5);
        self.silver_paper([x, band + 26, left, foot - band - 26]);
        for (j, kind) in v.future.iter().enumerate() {
            let column = (j % 4) as i32;
            let row = (j / 4) as i32;
            let a = x + 8 + (left - 10) * column / 4;
            let b = band + 30 + row * 24;
            if let Some(icon) = kind {
                self.art
                    .sprite(&mut self.canvas, "icon", 1, *icon, [a, b, 22, 22], 1.);
            }
            self.iv_text([a + 24, b, 19, 22], 0, "?", 0.5);
        }
        if v.future.is_empty() {
            self.iv_name([x + 14, band + 33, left - 28, 22], 0, "None", 0.);
        }
        let (start, top, w, h, rows) = if sheet {
            (x + left, y, width - left, foot - y, 4)
        } else {
            (x, y + 36, width, band - y - 36, 8)
        };
        self.silver_paper([start, top, w, h]);
        let count = (v.capacity.max(v.offered.len()).div_ceil(rows) * rows).min(8);
        let cell = (w - 12) / (count / rows) as i32;
        let step = (h - 8) / rows as i32;
        for i in 0..count {
            let b = [
                start + 6 + (i / rows) as i32 * cell,
                top + 4 + (i % rows) as i32 * step,
                cell,
                step,
            ];
            if i >= v.capacity {
                self.rect(b, 0, 132);
            }
            self.rect([b[0], b[1] + b[3] - 1, b[2], 1], 0, 120);
            if let Some(e) = v.offered.get(i) {
                self.inherit_skill(e, b, i == v.source, v.learning && i + 1 == v.offered.len());
                if v.inspectable() {
                    self.hits.push((b, Intent::Move(i)));
                }
            }
        }
        self.lesson_help(x, foot, width, &v.help);
        self.actions_at(&v.keys, 896, 8);
        if let Some((rows, selected)) = &v.answers {
            self.choice(rows, *selected, None, false);
        }
    }

    fn lesson_help(&mut self, x: i32, y: i32, w: i32, lines: &[String; 2]) {
        self.rect([x, y, w, 60], 0xdcdcdc, 245);
        self.art
            .sprite(&mut self.canvas, "common", 0, 0, [x, y, w, 60], 1.);
        for (i, line) in lines.iter().enumerate() {
            self.iv_text([x + 7, y + 3 + 27 * i as i32, w - 14, 26], 0, line, 0.);
        }
    }

    fn whisper(&mut self, v: &Lesson) {
        // Keep both inventories on either side of the teacher during
        // instruction, selection, the transfer itself and both questions.
        let modal = v.answers.is_some();
        // Napaea leans over the left column. Leave room for her
        // temple throughout the lesson, including the raised cursor.
        let width = self.skill_column_width(120);
        let teacher_width = self.skill_column_width(116);
        self.rect([18, 7, width, 35], 0, 249);
        if let Some(slot) = v.staged.get(v.dest).filter(|_| v.phase == 3 && !modal) {
            let label = if slot.id.is_some() {
                format!("Replace {}", slot.name)
            } else {
                "Empty slot".to_owned()
            };
            self.iv_text([28, 11, width - 20, 27], GOLD, &label, 0.);
        } else {
            self.result_label(208, [26, 12, 220, 24], "Select skill", GOLD);
        }
        for (right, x, width, name, entries, cap, pick) in [
            (
                false,
                18,
                width,
                &v.pupil,
                &v.staged,
                v.staged.len(),
                v.dest,
            ),
            (
                true,
                1262 - teacher_width,
                teacher_width,
                &v.teacher,
                &v.offered,
                v.capacity,
                v.source,
            ),
        ] {
            let active = !modal && v.phase == if right { 2 } else { 3 };
            self.rect([x, 42, width, 35], 0xffa000, 255);
            let mut name_width = width - 20;
            if !right && !entries.is_empty() {
                // Count the staged slots, including a pending new skill.
                // The cursor can leave a free slot and replace an existing one.
                let used = entries.iter().filter(|e| e.id.is_some()).count();
                let count = format!("{used}/{cap}");
                self.iv_number([x + width - 60, 47, 50, 24], 0, &count, 1.);
                name_width -= 58;
            }
            self.iv_text([x + 10, 44, name_width, 30], 0, name, 0.);
            self.silver_paper([x, 77, width, 314]);
            for i in (0..8).filter(|i| *i != pick).chain([pick]) {
                let y = 82 + 38 * i as i32;
                let bit = 1u8 << i;
                let focus = i == pick && active;
                let lifted = if focus {
                    (self.motion.lift(i) * 4.).round() as i32
                } else {
                    0
                };
                let b = [
                    x + 6 - lifted,
                    y - lifted,
                    width - 12 + 2 * lifted,
                    38 + 2 * lifted,
                ];
                if i >= cap {
                    self.rect(b, 0, 136);
                }
                self.rect([x + 6, y + 37, width - 12, 1], 0, 151);
                let Some(e) = entries.get(i) else {
                    if i < cap {
                        self.iv_text([x + 25, y + 6, 75, 25], 0, "---", 0.);
                    }
                    continue;
                };
                if right && i == v.source && matches!(v.phase, 3 | 4) {
                    self.rect(b, 0x91d520, 245);
                }
                let learned = !right && (v.changed | v.boosted) & bit != 0;
                self.inherit_skill(e, b, focus, learned);
                if right && v.blocked & bit != 0 {
                    self.rect(b, if focus { 0 } else { 0x999999 }, 106);
                }
                if active {
                    self.hits.push((b, Intent::Move(i)));
                }
            }
            if active && v.help.iter().any(|s| !s.is_empty()) {
                self.lesson_help(x, 391, width, &v.help);
            }
        }
        self.actions_at(&v.keys, 1262, 0);
        if let Some((answers, at)) = &v.answers {
            // Reuse the pupil's help area during the question. The centre
            // belongs to the speaking demon, including short busts.
            if answers.len() > 2 {
                return self.choice(answers, *at, None, false);
            }
            let x = 23;
            let w = width - 10;
            let step = 42;
            self.silver_paper([18, 391, width, step * answers.len() as i32 + 10]);
            for (i, label) in answers.iter().enumerate() {
                let y = 396 + i as i32 * step;
                let b = [x, y, w, step];
                let on = i == *at;
                if on {
                    self.rect(b, 0, 255);
                    self.result_label(278, [x + 15, y + step / 2 - 11, 11, 22], ">", LIME);
                }
                self.iv_text(
                    [x + 33, y + 6, w - 41, 30],
                    if on { 0xb3ff34 } else { 0 },
                    label,
                    0.,
                );
                self.hits.push((b, Intent::Choice(i)));
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Controls;
    use zakuro_core::services::hid::InputState;
    #[test]
    fn allocation_only_accepts_live_answers_and_keeps_them_left_of_flynn() {
        let stats = crate::pages::Level {
            help: Default::default(),
            keys: vec![],
            row: 4,
            left: 0,
            total: 5,
            old: [14; 7],
            new: [14, 14, 14, 14, 19, 152, 86],
        };
        for aspect in [1.6, 16. / 9., 21. / 9.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            let [_, y, w, h] = ui.review_band();
            let x = (w - 100) as f32 / 1280.;
            let first = (x, (y + 80) as f32 / 720.);
            let second = (x, (y + h - 38) as f32 / 720.);
            ui.allot_age = 40;
            ui.update(&View::Allot(stats.clone(), None), 1, None);
            assert_eq!(ui.hit(first, false), None);
            assert_eq!(ui.hit(second, false), None);
            let view = View::Allot(stats.clone(), Some((vec!["Yes".into(), "No".into()], 0)));
            ui.update(&view, 2, None);
            assert_eq!(ui.hit(first, false), Some(Intent::Choice(0)));
            assert_eq!(ui.hit(second, false), Some(Intent::Choice(1)));
            assert_eq!(ui.hit((0.9, 0.17), false), None);
            let mut input = InputState::default();
            Controls::default().apply(&view, &mut input, ui.hit(second, false));
            assert_eq!(input.buttons, Pad::DOWN);
        }
    }
    #[test]
    fn level_header_preserves_both_weapon_ratings_above_the_editable_rows() {
        let page = View::Level(crate::pages::Level {
            help: Default::default(),
            keys: vec![],
            row: 0,
            left: 0,
            total: 5,
            old: [7, 7, 78, 14, 14, 187, 102],
            new: [12, 7, 78, 14, 14, 194, 105],
        });
        for aspect in [1.6, 5. / 3., 16. / 9., 21. / 9.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            ui.update(&page, 1, None);
            let regions = ui.regions();
            let mut last = 0;
            for x in [8, 112] {
                let [left, y, w, h] = regions
                    .iter()
                    .find(|r| r.source == [x, 200, 100, 16])
                    .unwrap()
                    .dest;
                assert!(left > 0 && left + w <= ui.growth_width());
                assert!(y >= last && y + h <= 216);
                assert_eq!(w * 16, h * 100);
                last = y + h;
            }
        }
    }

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

    fn sample() -> Lesson {
        let e = crate::battle::Entry {
            rank: 0,
            id: Some(1),
            icon: None,
            name: "Agi".to_owned(),
            detail: "5 MP".to_owned(),
        };
        Lesson {
            teacher: "Teacher".into(),
            pupil: "Pupil".into(),
            offered: vec![e.clone(); 3],
            staged: vec![e; 5],
            source: 0,
            dest: 4,
            stage: 17,
            phase: 2,
            keys: vec![],
            answers: None,
            help: Default::default(),
            future: vec![],
            learning: false,
            capacity: 4,
            changed: 0,
            boosted: 8,
            blocked: 2,
        }
    }

    #[test]
    fn whisper_distinguishes_overwriting_media_from_filling_the_eighth_slot() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut v = sample();
        v.phase = 3;
        v.dest = 7;
        v.staged.resize(8, v.offered[0].clone());
        v.staged[6].name = "Media".into();
        v.staged[6].id = Some(84);
        v.staged[7].id = None;
        v.staged[7].name = "---".into();
        v.staged[7].detail.clear();
        let label = |ui: &Ui, from: usize, to: usize| {
            ui.canvas
                .data()
                .chunks_exact(1280 * 4)
                .take(to)
                .skip(from)
                .flat_map(|row| row[18 * 4..306 * 4].iter().copied())
                .collect::<Vec<_>>()
        };
        ui.update(&View::Lesson(v.clone()), 1, None);
        let empty = label(&ui, 7, 42);
        let seven = label(&ui, 42, 77);
        let hit = |ui: &Ui, y: f32| ui.hit((100. / 1280., y / 720.), false);
        assert_eq!(hit(&ui, 367.), Some(Intent::Move(7)));
        assert_eq!(hit(&ui, 329.), Some(Intent::Move(6)));
        v.dest = 6;
        ui.update(&View::Lesson(v.clone()), 2, None);
        assert_ne!(label(&ui, 7, 42), empty);
        assert_eq!(label(&ui, 42, 77), seven);
        v.dest = 7;
        v.phase = 4;
        v.staged[7].id = Some(37);
        v.staged[7].name = "Megido".into();
        ui.update(&View::Lesson(v), 3, None);
        assert_ne!(label(&ui, 42, 77), seven);
        assert_eq!(hit(&ui, 367.), None);
    }

    #[test]
    fn whisper_owns_only_the_active_column_and_then_the_answers() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut v = sample();
        for (frame, phase) in [20, 10, 2, 3, 4, 5, 99, 100, 101].into_iter().enumerate() {
            v.phase = phase;
            v.answers = (phase == 100).then(|| (vec!["Yes".into(), "No".into()], 0));
            let page = View::Lesson(v.clone());
            ui.update(&page, frame as u64 + 1, None);
            let hit = |x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
            assert_eq!(hit(1090., 100.), (phase == 2).then_some(Intent::Move(0)));
            assert_eq!(hit(995., 100.), None);
            assert_eq!(hit(1090., 215.), None);
            assert_eq!(hit(105., 251.), (phase == 3).then_some(Intent::Move(4)));
            assert_eq!(hit(270., 251.), None);
            assert_eq!(hit(360., 251.), None);
            assert_eq!(hit(105., 297.), None);
            assert_eq!(hit(570., 342.), None);
            assert_eq!(hit(100., 415.), (phase == 100).then_some(Intent::Choice(0)));
            assert_eq!(hit(100., 463.), (phase == 100).then_some(Intent::Choice(1)));
            assert_eq!(hit(100., 490.), None);
            assert_eq!(hit(825., 342.), None);
        }
    }

    #[test]
    fn passive_and_learned_rows_navigate_without_advancing() {
        let mut ctl = Controls::default();
        let mut v = sample();
        for (stage, phase) in [(17, 2), (13, 4), (13, 3), (11, 2)] {
            v.stage = stage;
            v.phase = phase;
            v.source = 0;
            let mut input = InputState::default();
            ctl.apply(&View::Lesson(v.clone()), &mut input, Some(Intent::Move(1)));
            if (stage, phase) == (17, 2) || v.inspectable() {
                assert_eq!(input.buttons, Pad::DOWN)
            } else {
                assert!(input.buttons.is_empty())
            }
            v.source = 1;
            for _ in 0..16 {
                let mut input = InputState::default();
                ctl.apply(&View::Lesson(v.clone()), &mut input, None);
                assert!(!input.buttons.contains(Pad::A));
            }
        }
    }
}
