use super::*;
use crate::pages::Lesson;

/// The page of a demon's new level, which the game still shows for some ticks
/// after it is done with it. Until then the stats and skills stay in place.
#[derive(Default)]
pub struct Farewell {
    page: Option<View>,
    since: Option<u64>,
}

impl Farewell {
    /// Ticks after which the view is taken as it is.
    const LATEST: u64 = 40;

    pub fn settle(&mut self, view: &mut View, tick: u64) {
        self.step(view, bars::shown(), tick);
    }

    fn step(&mut self, view: &mut View, shown: bool, tick: u64) {
        if let View::Lesson(v) = view {
            self.since = None;
            self.page = (v.stage == 11).then(|| {
                let (keys, answers) = (Vec::new(), None);
                View::Lesson(Lesson {
                    keys,
                    answers,
                    ..v.clone()
                })
            });
            return;
        }
        let since = *self.since.get_or_insert(tick);
        match &self.page {
            Some(page)
                if shown
                    && tick.saturating_sub(since) <= Self::LATEST
                    && matches!(view, View::Hidden | View::Actions(_)) =>
            {
                *view = page.clone();
            }
            _ => self.page = None,
        }
    }
}

/// The slots each list of a whisper has, and where the lists end.
const WHISPERED: usize = 8;
const COLUMNS_END: i32 = 87 + 38 * WHISPERED as i32;
/// What a whisper is at while the first one of a game is explained.
const INSTRUCTIONS: u32 = 20;

/// Where the answers after a whisper begin.
const ANSWERS: i32 = 560;

impl Ui {
    pub(super) fn result_label(&mut self, index: u16, b: Box2, fallback: &str, color: u32) {
        if !self
            .art
            .sprite(&mut self.canvas, "levelupresult", 0, index, b, 1.)
        {
            self.iv_text(b, color, fallback, 0.5);
        }
    }
}

impl Ui {
    pub(super) fn lesson(&mut self, v: &Lesson) {
        if v.stage == 17 {
            self.whisper(v);
            return;
        }
        if scene::growth_sheet(&self.previous) {
            self.level_skills(v);
            return;
        }
        // Before the reveal the teacher speaks over a centred bust. The list
        // is where a whisper has it, so it stays in place if one follows.
        let width = self.skill_column_width(116);
        let x = 1262 - width;
        let side @ [from, wide] = self.whisper_side([x, width]);
        self.whisper_sheet(side, v.capacity, 38);
        self.iv_text([x + 15, 47, width - 110, 27], 0xffffff, &v.teacher, 0.);
        self.iv_text([x + width - 86, 47, 74, 27], 0xffa000, "Skills", 1.);
        let rows = v.offered.len().min(8);
        for i in (0..rows).filter(|i| *i != v.source).chain([v.source]) {
            let Some(e) = v.offered.get(i).filter(|_| i < rows) else {
                continue;
            };
            let on = i == v.source;
            let color = match (v.learning && i + 1 == v.offered.len(), on) {
                (true, true) => LIME,
                (true, false) => 0x177711,
                (_, true) => 0xffffff,
                _ => 0,
            };
            let y = 82 + 38 * i as i32;
            self.column_row(e, [x, y, width, 38], on, color, true);
            if v.inspectable() {
                self.hits.push(([from, y, wide, 38], Intent::Move(i)));
            }
        }
        let foot = self.skills_to_come([x, 91 + 38 * 8, width], &v.future);
        let help = v.help.each_ref().map(String::as_str);
        self.help_box([from, foot, wide, 61]);
        self.column_lines([x, foot, width, 61], &help);
        self.actions_at(&v.keys, 896, 8);
        if let Some((rows, selected)) = &v.answers {
            self.choice(rows, *selected, None, false);
        }
    }

    /// The skills below the stats of a demon whose level went up, like the
    /// sheet of its Status page.
    fn level_skills(&mut self, v: &Lesson) {
        let area @ [x, y, width, height] = scene::lesson_sheet(self.viewport[1]);
        let (title, band, paper, help) = (28, 25, 42, 61);
        let list = y + title;
        let next = y + height - help - paper - band;
        self.page(area);
        self.rect([x, y, width, title], 0, 255);
        self.iv_title([x, y + 3, width, 22], 0xffa000, "SKILLS");
        self.glass([x, list, width, next - list]);
        // One column, or two for those with room for more than four.
        let columns = v.capacity.max(v.offered.len()).div_ceil(4).clamp(1, 2);
        let cell = (width - 12) / columns as i32;
        let step = (next - list - 4) / 4;
        let row = |i: usize| {
            let (column, line) = ((i / 4) as i32, (i % 4) as i32);
            [x + 6 + column * cell, list + 2 + line * step, cell, step]
        };
        for column in 0..columns {
            let [x, y, w, _] = row(4 * column);
            self.rules([x + 4, y, w - 8], step, 4);
        }
        for i in v.capacity..4 * columns {
            let [x, y, w, h] = row(i);
            self.rect([x + 4, y + 2, w - 8, h - 4], 0, 132);
        }
        let last = v.offered.len();
        for on in [false, true] {
            for (i, e) in v.offered.iter().enumerate().take(4 * columns) {
                if (i == v.source) != on {
                    continue;
                }
                let [x, y, w, h] = row(i);
                let color = match (v.learning && i + 1 == last, on) {
                    (true, true) => LIME,
                    (true, false) => 0x177711,
                    (_, true) => 0xffffff,
                    _ => 0,
                };
                let lift = if on { 2 } else { 0 };
                let b = [x, y - lift, w, h + 2 * lift];
                if on {
                    self.lit_bar(b);
                }
                self.sheet_row(e, b, on, color);
            }
        }
        self.rect([x, next, width, band], 0xffa400, 255);
        self.iv_title([x, next + 2, width, 22], 0, "Learnable Skills");
        let under = next + band;
        self.art.sprite(
            &mut self.canvas,
            "common",
            0,
            0,
            [x, under, width, paper],
            1.,
        );
        if v.future.is_empty() {
            self.iv_name([x + 16, under + 10, width - 32, 22], 0, "None", 0.);
        }
        for (i, icon) in v.future.iter().enumerate() {
            let x = x + 9 + 64 * i as i32;
            if let Some(icon) = icon {
                self.art.sprite(
                    &mut self.canvas,
                    "icon",
                    1,
                    *icon,
                    [x, under + 7, 28, 28],
                    1.,
                );
            }
            self.iv_text([x + 31, under + 7, 24, 28], 0, "?", 0.5);
        }
        let foot = under + paper;
        self.help_box([x, foot, width, help]);
        for (i, line) in v.help.iter().enumerate() {
            let y = foot + 5 + 26 * i as i32;
            self.iv_text([x + 9, y, width - 18, 26], 0x201e20, line, 0.);
        }
        self.actions_at(&v.keys, 896, 8);
        if let Some((rows, selected)) = &v.answers {
            self.choice(rows, *selected, None, false);
        }
    }

    fn whisper(&mut self, v: &Lesson) {
        // The first lesson has its instructions right across the screen.
        if v.phase != INSTRUCTIONS {
            self.whisper_columns(v);
        }
        self.actions_at(&v.keys, 1262, 2);
        if let Some((answers, at)) = &v.answers {
            if answers.len() > 2 {
                return self.choice(answers, *at, None, false);
            }
        }
        self.whisper_answers(v.answers.as_ref(), COLUMNS_END + 4, 13);
    }

    /// Both inventories, on either side of the teacher.
    fn whisper_columns(&mut self, v: &Lesson) {
        let modal = v.answers.is_some();
        // Napaea leans over the left column. Leave room for her
        // temple throughout the lesson, including the raised cursor.
        let width = self.skill_column_width(120);
        let teacher_width = self.skill_column_width(116);
        // Every slot there can be, as on the lower screen.
        let rows = WHISPERED;
        let end = COLUMNS_END;
        // The scene shows through them, and they come from the sides of the
        // screen where it ends there.
        let left = self.whisper_side([18, width]);
        self.rect([left[0], 0, left[1] - 34, 38], 0, 255);
        self.whisper_sheet(left, v.staged.len(), 38);
        let right = self.whisper_side([1262 - teacher_width, teacher_width]);
        self.whisper_sheet(right, v.capacity, 38);
        if let Some(slot) = v.staged.get(v.dest).filter(|_| v.phase == 3 && !modal) {
            let label = if slot.id.is_some() {
                format!("Replace {}", slot.name)
            } else {
                "Empty slot".to_owned()
            };
            self.iv_text([33, 8, width - 72, 26], GOLD, &label, 0.);
        } else {
            self.result_label(208, [30, 8, 206, 22], "Select skill", GOLD);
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
            let mut name_width = width - 24;
            if !right && !entries.is_empty() {
                // Count the staged slots, including a pending new skill.
                // The cursor can leave a free slot and replace an existing one.
                let used = entries.iter().filter(|e| e.id.is_some()).count();
                let count = format!("{used}/{cap}");
                self.iv_number([x + width - 74, 48, 50, 24], 0xffffff, &count, 1.);
                name_width -= 70;
            }
            self.iv_text([x + 15, 47, name_width - 3, 27], 0xffffff, name, 0.);
            if right {
                self.whispering_head([x - 2, 37]);
            }
            for i in (0..rows).filter(|i| *i != pick).chain([pick]) {
                let bit = 1u8 << i;
                let focus = i == pick && active;
                let b = [x, 82 + 38 * i as i32, width, 38];
                let Some(e) = entries.get(i) else {
                    if i < cap {
                        self.iv_text([x + 48, b[1] + 9, 75, 24], 0, "---", 0.);
                    }
                    continue;
                };
                if right && i == v.source && v.phase == 3 {
                    let [from, wide] = self.whisper_side([x, width]);
                    self.rect([from, b[1] + 2, wide, 36], 0x91d520, 255);
                }
                let learned = !right && (v.changed | v.boosted) & bit != 0;
                // Those he has already, or cannot learn, have a gray name.
                let useless = right && v.blocked & bit != 0;
                let color = match (learned, focus) {
                    _ if useless && focus => 0x626064,
                    _ if useless => 0x747274,
                    (true, true) => 0x6eff00,
                    (true, false) => 0x168400,
                    (false, true) => 0xffffff,
                    _ => 0,
                };
                if right || !self.whispered_row(i, e, b, color) {
                    self.column_row(e, b, focus, color, true);
                }
                if active {
                    let [from, wide] = self.whisper_side([x, width]);
                    self.hits.push(([from, b[1], wide, 38], Intent::Move(i)));
                }
            }
            if active && v.help.iter().any(|s| !s.is_empty()) {
                let help = v.help.each_ref().map(String::as_str);
                let [from, wide] = self.whisper_side([x, width]);
                self.help_box([from, end, wide, 61]);
                self.column_lines([x, end, width, 61], &help);
            }
        }
    }

    /// Where the paper of a column begins, and how wide it is.
    pub(super) fn whisper_side(&self, [x, w]: [i32; 2]) -> [i32; 2] {
        match self.viewport[0] > 1280 {
            true => [x, w],
            _ if x < 640 => [0, x + w],
            _ => [x, 1280 - x],
        }
    }

    /// What a demon may learn later on, below its skills, and where that ends.
    /// That is above the speech, even with two lines of them.
    pub(super) fn skills_to_come(
        &mut self,
        [x, y, width]: [i32; 3],
        future: &[Option<u16>],
    ) -> i32 {
        let [from, wide] = self.whisper_side([x, width]);
        let lines = future.len().div_ceil(4).max(1) as i32;
        let (band, line) = (28, if lines > 1 { 26 } else { 32 });
        let foot = y + band + line * lines + 2;
        self.glass([from, y + band, wide, foot - y - band]);
        self.skill_band([x, y, width], "Learnable Skills");
        if future.is_empty() {
            self.iv_text([x + 48, foot - 28, 75, 24], 0, "None", 0.);
        }
        self.to_come([x + 5, y + band + 1, width - 5, line], future, 4);
        foot
    }

    /// A plate inside such a column, with what follows it.
    pub(super) fn skill_band(&mut self, [x, y, width]: [i32; 3], title: &str) {
        let [from, wide] = self.whisper_side([x, width]);
        self.rect([from, y, wide, 28], 0, 255);
        self.iv_text([x + 15, y + 3, width - 30, 24], 0xffa000, title, 0.);
    }

    /// What a list is on: the plate with its name, and its paper. Slots that
    /// are not open yet only darken the scene.
    pub(super) fn whisper_sheet(&mut self, [x, width]: [i32; 2], open: usize, step: i32) {
        const ROWS: i32 = 8;
        let open = (open as i32).min(ROWS);
        self.glass([x, 78, width, 4 + step * open]);
        self.rect([x, 42, width, 36], 0, 255);
        let (locked, end) = (82 + step * open, 91 + step * ROWS);
        self.rect([x, locked, width, end - locked], 0, 138);
        self.rules([x, 82, width], step, open);
        for i in open + 1..ROWS {
            self.rect([x, 81 + step * i, width, 2], 0xffffff, 60);
        }
    }

    /// The answers at the end are below the lists, right above the speech, on
    /// paper between two black lines as on the lower screen. It goes all across
    /// the screen, or as far as the lists do. Like there it
    /// comes from the right, has its words once it is there, and goes on to
    /// the left.
    pub(super) fn whisper_answers(
        &mut self,
        live: Option<&(Vec<String>, usize)>,
        y: i32,
        paper: i32,
    ) {
        const STEP: i32 = 36;
        const EDGE: i32 = 3;
        let open = live.is_some();
        let full = if open {
            popup::Popups::ASK
        } else {
            popup::Popups::ASKED
        };
        let level = self.popups.ask.level(open, full);
        let last = self.popups.asked.clone();
        let Some((answers, at)) = live.or(last.as_ref()).filter(|_| level > 0) else {
            return;
        };
        let [left, _] = self.whisper_side([18, 0]);
        let wide = 1280 - 2 * left;
        let tall = STEP * answers.len() as i32 + 2 * paper;
        let row = |i: usize| [left, y + paper + STEP * i as i32, wide, STEP];
        let (way, shown) = if open {
            (rail::to_go(level.into()) * 4., level as f32 / 16.)
        } else {
            // Its words go first.
            ((level as f32 / 8. - 1.).min(0.) * 1280., 1.)
        };
        let there = open && level == full;
        self.popup(
            [0, y, 1280, tall],
            way,
            |_| shown,
            |ui| {
                ui.glass([left, y + EDGE, wide, tall - 2 * EDGE]);
                for y in [y, y + tall - EDGE] {
                    ui.rect([left, y, wide, EDGE], 0, 255);
                }
                ui.rect(row(*at), 0, 255);
                for (i, label) in answers.iter().enumerate().filter(|_| there) {
                    let [_, y, ..] = row(i);
                    let ink = if i == *at { destinations::GREEN } else { 0 };
                    ui.iv_text(
                        [ANSWERS, y + 5, left + wide - 16 - ANSWERS, 30],
                        ink,
                        label,
                        0.,
                    );
                }
            },
        );
        if there {
            let [_, y, ..] = row(*at);
            let home = [ANSWERS - 48, y + STEP / 2 - 12, 12, 24];
            self.arrow(home, destinations::Motion::Sways);
        }
        if there {
            let rows = (0..answers.len()).map(|i| (row(i), Intent::Choice(i)));
            self.hits.extend(rows);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Controls;
    use zakuro_core::services::hid::InputState;
    #[test]
    fn allocation_only_accepts_live_answers_and_keeps_them_below_his_face() {
        let mut stats = crate::pages::Level {
            asks: false,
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
            // Right above the question, on the right.
            let end =
                (180. * ui.viewport[1] as f32 / 240. - (ui.viewport[1] - 720) as f32 / 2.) - 14.;
            let [yes, no] = [end - 75., end - 25.].map(|y| (0.9, y / 720.));
            // A message leaves the game's own page as it is.
            stats.asks = false;
            ui.update(&View::Allot(stats.clone(), None), 1, None);
            assert!(ui.canvas.data().iter().all(|v| *v == 0));
            assert_eq!([yes, no].map(|at| ui.hit(at, false)), [None; 2]);
            stats.asks = true;
            let view = View::Allot(stats.clone(), Some((vec!["Yes".into(), "No".into()], 0)));
            ui.update(&View::Allot(stats.clone(), None), 2, None);
            assert_eq!([yes, no].map(|at| ui.hit(at, false)), [None; 2]);
            ui.update(&view, 3, None);
            assert_eq!(ui.hit(yes, false), Some(Intent::Choice(0)));
            assert_eq!(ui.hit(no, false), Some(Intent::Choice(1)));
            assert_eq!(ui.hit((0.2, 0.5), false), None);
            let mut input = InputState::default();
            Controls::default().apply(&view, &mut input, ui.hit(no, false));
            assert_eq!(input.buttons, Pad::DOWN);
        }
    }
    #[test]
    fn stat_arrow_moves_before_edit_and_never_confirms() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut v = crate::pages::Level {
            asks: false,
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
        for tick in 1..=20 {
            ui.step_allot(&start);
            ui.update(&start, tick, None);
        }
        let hit = |x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
        assert_eq!(hit(720., 423.), None);
        assert_eq!(hit(186., 300.), None);
        let add = hit(186., 423.);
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
        let (less, name) = (hit(102., 423.), hit(32., 423.));
        assert_eq!(less, Some(Intent::Stat(1, Pad::LEFT)));
        assert_eq!(name, Some(Intent::Stat(1, Pad::empty())));
        for intent in [add, less, name] {
            input = InputState::default();
            ctl.apply(&same, &mut input, intent);
            assert!(input.buttons.is_empty());
        }
        v.new[1] += 1;
        ctl.apply(&View::Level(v), &mut input, less);
        assert_eq!(input.buttons, Pad::LEFT);
        ui.update(&View::Actions(vec![Action(Pad::A, "OK")]), 21, None);
        assert!(ui.hit((186. / 1280., 423. / 720.), false).is_none());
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
    fn the_level_page_stays_while_the_game_still_shows_it() {
        let mut v = sample();
        (v.stage, v.phase) = (11, 1);
        let page = View::Lesson(v);
        let mut leaving = Farewell::default();
        let mut step = |view: &View, shown, tick| {
            let mut view = view.clone();
            leaving.step(&mut view, shown, tick);
            view
        };
        assert_eq!(step(&page, true, 1), page);
        assert_eq!(step(&View::Hidden, true, 2), page);
        assert_eq!(step(&View::Hidden, true, 3), page);
        assert_eq!(step(&View::Hidden, false, 4), View::Hidden);
        // It does not come back, and never outlasts its time.
        assert_eq!(step(&View::Hidden, true, 5), View::Hidden);
        step(&page, true, 6);
        assert_eq!(step(&View::Hidden, true, 7), page);
        assert_eq!(step(&View::Hidden, true, 60), View::Hidden);
        // Anything else that can be used is not kept waiting.
        step(&page, true, 61);
        assert_eq!(step(&View::ResultNext, true, 62), View::ResultNext);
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
            // The answers are between the lists, right above the speech.
            for x in [5., 640., 1275.] {
                assert_eq!(hit(x, 425.), (phase == 100).then_some(Intent::Choice(0)));
                assert_eq!(hit(x, 462.), (phase == 100).then_some(Intent::Choice(1)));
                assert_eq!(hit(x, 392.), None);
                assert_eq!(hit(x, 490.), None);
            }
            assert_eq!(hit(825., 342.), None);
        }
    }

    #[test]
    fn the_answers_after_a_whisper_come_from_the_right_and_leave_to_the_left() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        let mut v = sample();
        let mut step = |v: &Lesson, tick| {
            let page = View::Lesson(v.clone());
            ui.animation[0] |= ui.popups.sample(&page, tick);
            ui.update(&page, tick, None);
            // How far the bar of the chosen one reaches, and its answers.
            let zoom = ui.canvas.zoom;
            let y = (410. * zoom) as u32;
            let dark = |x: &u32| {
                let p = ui.layer().pixel((*x as f32 * zoom) as u32, y).unwrap();
                p.alpha() == 255 && p.red() == 0
            };
            let bar: Vec<_> = (0..1280).filter(dark).collect();
            let row = |h: &&(Box2, Intent)| matches!(h.1, Intent::Choice(_));
            (
                bar.first().copied().zip(bar.last().copied()),
                ui.hits.iter().filter(row).count(),
            )
        };
        step(&v, 1);
        assert_eq!(step(&v, 2), (None, 0));
        v.answers = Some((vec!["Yes".into(), "No".into()], 0));
        // Three steps of delay, and then those of the lower screen.
        for tick in 3..=6 {
            assert_eq!(step(&v, tick), (None, 0), "{tick}");
        }
        for tick in 7..23 {
            step(&v, tick);
        }
        assert_eq!(step(&v, 24), (Some((20, 1279)), 0));
        assert_eq!(step(&v, 26), (Some((0, 1279)), 2));
        // It can no longer be used while it goes.
        v.answers = None;
        assert_eq!(step(&v, 27), (Some((0, 1279)), 0));
        assert_eq!(step(&v, 31), (Some((0, 959)), 0));
        assert_eq!(step(&v, 37), (None, 0));
    }

    #[test]
    fn a_whisper_lets_the_scene_through_and_leaves_the_teacher_free() {
        for (aspect, wide) in [(16. / 9., false), (21. / 9., true)] {
            let mut ui = Ui::new(None, aspect).unwrap();
            let mut v = sample();
            v.phase = 99;
            v.answers = Some((vec!["Yes".into(), "No".into()], 0));
            for tick in 1..60 {
                let page = View::Lesson(v.clone());
                ui.animation[0] |= ui.popups.sample(&page, tick);
                ui.update(&page, tick, None);
            }
            let alpha = |x: i32, y: i32| {
                let [x, y, ..] = ui.canvas.place([x, y, 1, 1]).map(|v| v as u32);
                ui.canvas.pixel(x, y).unwrap().alpha()
            };
            let paper = 200..230;
            // The lists go on to the sides, where those are of the screen.
            assert!([60, 1200].iter().all(|x| paper.contains(&alpha(*x, 80))));
            for x in [1, 1278] {
                assert_eq!(paper.contains(&alpha(x, 80)), !wide);
            }
            // Nothing is on the teacher. The plates with the names are as wide
            // as the paper below them, down to it.
            let (left, right) = (
                18 + ui.skill_column_width(120),
                1262 - ui.skill_column_width(116),
            );
            assert!(paper.contains(&alpha(left - 2, 80)));
            assert!((left..right).all(|x| alpha(x, 80) == 0 && alpha(x, 300) == 0));
            assert_eq!([alpha(left - 2, 50), alpha(left - 2, 76)], [255, 255]);
            assert_eq!([alpha(right + 1, 50), alpha(right + 1, 76)], [255, 255]);
            // The answers have the same paper, up to the lines around it.
            let [from, to] = if wide { [18, 1261] } else { [0, 1279] };
            for x in [from, 640, to] {
                assert!(paper.contains(&alpha(x, 460)));
                assert_eq!(alpha(x, 396), 255);
            }
            if wide {
                assert_eq!([alpha(from - 1, 460), alpha(to + 1, 460)], [0, 0]);
            }
        }
    }

    #[test]
    fn nothing_lies_over_the_instructions_of_the_first_whisper() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        let mut v = sample();
        v.keys.clear();
        let mut clear = |phase, tick| {
            v.phase = phase;
            ui.update(&View::Lesson(v.clone()), tick, None);
            let [x, y, ..] = ui.canvas.place([60, 200, 1, 1]).map(|v| v as u32);
            ui.canvas.pixel(x, y).unwrap().alpha() == 0
        };
        assert!(!clear(1, 1));
        assert!(clear(INSTRUCTIONS, 2));
        assert!(!clear(2, 3));
    }

    #[test]
    fn a_lesson_has_its_list_where_a_whisper_has_it() {
        for (aspect, wide) in [(1.6, false), (16. / 9., false), (21. / 9., true)] {
            let mut ui = Ui::new(None, aspect).unwrap();
            let mut v = sample();
            (v.stage, v.phase, v.source) = (12, 0, 1);
            v.help = ["Weak fire attack".into(), "Target: 1 enemy".into()];
            for future in [0, 4, 8] {
                v.future = vec![Some(1); future];
                ui.update(&View::Lesson(v.clone()), 1 + future as u64, None);
                let alpha = |x: i32, y: i32| {
                    let [x, y, ..] = ui.canvas.place([x, y, 1, 1]).map(|v| v as u32);
                    ui.canvas.pixel(x, y).unwrap().alpha()
                };
                let paper = 200..230;
                let left = 1262 - ui.skill_column_width(116);
                // The scene shows through it, and it goes on to the side.
                for x in [left + 2, 1200] {
                    assert!(paper.contains(&alpha(x, 80)), "{}", alpha(x, 80));
                    // So do the slots that are not open yet.
                    assert!((130..150).contains(&alpha(x, 250)), "{}", alpha(x, 250));
                }
                assert_eq!(paper.contains(&alpha(1278, 80)), !wide);
                // Nothing is on the teacher, and nothing below the speech.
                assert!((0..left - 28).all(|x| alpha(x, 140) == 0));
                assert!((0..1280).all(|x| alpha(x, 541) == 0));
                // All of the chosen row comes out.
                assert_eq!([alpha(left - 4, 138), alpha(1258, 138)], [255; 2]);
                assert_eq!([alpha(left - 4, 180), alpha(left - 4, 90)], [0; 2]);
            }
        }
    }
    #[test]
    fn all_of_the_chosen_row_comes_out_in_both_lists_of_a_whisper() {
        for (aspect, wide) in [(16. / 9., false), (21. / 9., true)] {
            for (phase, slot) in [(2, 0), (3, 1)] {
                let mut ui = Ui::new(None, aspect).unwrap();
                let mut v = sample();
                (v.phase, v.source, v.dest) = (phase, 0, 1);
                ui.update(&View::Lesson(v), 1, None);
                // Above the words of the row, where its bar is plain black,
                // and the paper of the one that follows it.
                let top = 82 + 38 * slot;
                let pixel = |x: i32, y: i32| {
                    let [x, y, ..] = ui.canvas.place([x, y, 1, 1]).map(|v| v as u32);
                    ui.canvas.pixel(x, y).unwrap()
                };
                let bar = |x: &i32| {
                    let p = pixel(*x, top - 6);
                    p.alpha() == 255 && p.red() == 0
                };
                let half = if phase == 2 { 640..1280 } else { 0..640 };
                let black: Vec<_> = half.clone().filter(bar).collect();
                let paper: Vec<_> = half
                    .filter(|x| pixel(*x, 82 + 38 * 3 + 8).red() > 200)
                    .collect();
                let [from, to] = [black[0], black[black.len() - 1]];
                let [left, right] = [paper[0], paper[paper.len() - 1]];
                // From one end of the paper to the other, and over its edge
                // on the side of the teacher.
                if phase == 2 {
                    assert_eq!([from, to], [left - 19, right]);
                } else {
                    assert_eq!([from, to], [left, right + 19]);
                }
                let sides = if wide { [18, 1261] } else { [0, 1279] };
                assert!(sides.contains(&if phase == 2 { to } else { from }));
                // It can be clicked wherever it is paper.
                let hits: Vec<_> = ui
                    .hits
                    .iter()
                    .filter(|h| h.1 == Intent::Move(slot as usize))
                    .collect();
                assert_eq!([hits[0].0[0], hits[0].0[2]], [left, right + 1 - left]);
            }
        }
    }

    #[test]
    fn a_whisper_shows_every_slot_there_can_be() {
        for (capacity, slots) in [(4, 4), (6, 5), (8, 8)] {
            let mut ui = Ui::new(None, 16. / 9.).unwrap();
            let mut v = sample();
            v.capacity = capacity;
            v.staged.resize(slots, v.offered[0].clone());
            v.dest = 0;
            ui.update(&View::Lesson(v), 1, None);
            let zoom = ui.canvas.zoom;
            let locked = |x: f32, slot: usize| {
                // Only dark there, and nothing of the light paper.
                let y = 82. + 38. * slot as f32 + 8.;
                let p = ui.layer().pixel((x * zoom) as u32, (y * zoom) as u32);
                let p = p.unwrap();
                p.red() == 0 && (100..200).contains(&p.alpha())
            };
            for slot in 0..8 {
                assert_eq!(locked(28., slot), slot >= slots, "{slot}");
                assert_eq!(locked(1250., slot), slot >= capacity, "{slot}");
            }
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
