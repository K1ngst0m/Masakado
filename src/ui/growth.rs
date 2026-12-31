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
        // Before the reveal the teacher speaks over a centred bust.
        // Anchor a single list outside the nameplate on the right.
        let width = self.skill_column_width(116);
        let [x, y] = [1262 - width, 31];
        // Four rows, or eight for those with room for more than four.
        let rows = 4 * v.capacity.max(v.offered.len()).div_ceil(4).clamp(1, 2);
        let step = if rows == 4 { 38 } else { 30 };
        self.column_title([x, y, width, 36], "Skills", &v.teacher);
        let list = y + 36;
        let end = list + 10 + step * rows as i32;
        self.column_paper([x, list, width, end - list]);
        self.column_rows([x, list + 5, width], step, v.capacity as i32, rows as i32);
        let chosen = |i: &usize| *i == v.source;
        let shown = v.offered.len().min(rows);
        for i in (0..shown)
            .filter(|i| !chosen(i))
            .chain((0..shown).filter(chosen))
        {
            let on = chosen(&i);
            let color = match (v.learning && i + 1 == v.offered.len(), on) {
                (true, true) => LIME,
                (true, false) => 0x177711,
                (_, true) => 0xffffff,
                _ => 0,
            };
            let b = [x, list + 5 + i as i32 * step, width, step];
            self.column_row(&v.offered[i], b, on, color, false);
            if v.inspectable() {
                self.hits.push((b, Intent::Move(i)));
            }
        }
        self.rect([x, end, width, 26], 0xffa400, 255);
        self.iv_title([x, end + 3, width, 22], 0, "Learnable Skills");
        let lines = v.future.len().div_ceil(4).max(1) as i32;
        let paper = [x, end + 26, width, 30 * lines + 8];
        self.column_paper(paper);
        if v.future.is_empty() {
            self.iv_name([x + 16, end + 35, width - 28, 22], 0, "None", 0.);
        }
        self.to_come([x, end + 30, width, 30], &v.future, 4);
        let help = v.help.each_ref().map(String::as_str);
        self.column_help([x, paper[1] + paper[3], width, 61], &help);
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
        // Keep both inventories on either side of the teacher during
        // instruction, selection, the transfer itself and both questions.
        let modal = v.answers.is_some();
        // Napaea leans over the left column. Leave room for her
        // temple throughout the lesson, including the raised cursor.
        let width = self.skill_column_width(120);
        let teacher_width = self.skill_column_width(116);
        // Every slot there can be, as on the lower screen.
        let rows = 8;
        let end = 87 + 38 * rows as i32;
        self.rect([18, 2, width, 40], 0, 255);
        if !v.keys.is_empty() {
            self.rect([1262 - teacher_width, 2, teacher_width, 40], 0, 255);
        }
        if let Some(slot) = v.staged.get(v.dest).filter(|_| v.phase == 3 && !modal) {
            let label = if slot.id.is_some() {
                format!("Replace {}", slot.name)
            } else {
                "Empty slot".to_owned()
            };
            self.iv_text([33, 12, width - 28, 26], GOLD, &label, 0.);
        } else {
            self.result_label(208, [30, 11, 206, 22], "Select skill", GOLD);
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
            self.rect([x, 42, width, 35], 0xffa400, 255);
            let mut name_width = width - 24;
            if !right && !entries.is_empty() {
                // Count the staged slots, including a pending new skill.
                // The cursor can leave a free slot and replace an existing one.
                let used = entries.iter().filter(|e| e.id.is_some()).count();
                let count = format!("{used}/{cap}");
                self.iv_number([x + width - 62, 48, 50, 24], 0, &count, 1.);
                name_width -= 58;
            }
            self.iv_text([x + 15, 48, name_width - 3, 27], 0, name, 0.);
            if right {
                self.whispering_head([x - 2, 37]);
            }
            self.column_paper([x, 77, width, end - 77]);
            self.column_rows([x, 82, width], 38, rows as i32, rows as i32);
            for i in cap..rows {
                self.locked_row([x + 6, 82 + 38 * i as i32, width - 12, 38]);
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
                    self.rect([x + 6, b[1] + 2, width - 12, 34], 0x91d520, 255);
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
                    self.hits.push((b, Intent::Move(i)));
                }
            }
            if active && v.help.iter().any(|s| !s.is_empty()) {
                let help = v.help.each_ref().map(String::as_str);
                self.column_help([x, end, width, 61], &help);
            }
        }
        self.actions_at(&v.keys, 1262, 2);
        if let Some((answers, at)) = &v.answers {
            if answers.len() > 2 {
                return self.choice(answers, *at, None, false);
            }
        }
        self.whisper_answers(v.answers.as_ref(), end + 4);
    }

    /// The question at the end is a strip across the screen, as on the lower
    /// one, between the lists and the speech. It comes from the right, has its
    /// words once it is there, and goes on to the left.
    fn whisper_answers(&mut self, live: Option<&(Vec<String>, usize)>, y: i32) {
        const STEP: i32 = 36;
        const PAPER: i32 = 13;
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
        let area = [0, y, 1280, STEP * answers.len() as i32 + 2 * PAPER];
        let row = |i: usize| [0, y + PAPER + STEP * i as i32, 1280, STEP];
        let (way, shown) = if open {
            (rail::to_go(level.into()) * 4., level as f32 / 16.)
        } else {
            // Its words go first.
            ((level as f32 / 8. - 1.).min(0.) * 1280., 1.)
        };
        let there = open && level == full;
        self.popup(
            area,
            way,
            |_| shown,
            |ui| {
                let [x, y, w, h] = area;
                ui.rect(area, 0xf4f1f4, 226);
                ui.rect([x, y, w, 3], 0, 255);
                ui.rect([x, y + h - 3, w, 3], 0, 255);
                ui.rect(row(*at), 0, 255);
                for (i, label) in answers.iter().enumerate().filter(|_| there) {
                    let [_, y, ..] = row(i);
                    let ink = if i == *at { destinations::GREEN } else { 0 };
                    ui.iv_text([ANSWERS, y + 5, 1240 - ANSWERS, 30], ink, label, 0.);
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
            // The strip of answers is as wide as the screen, below both lists.
            for x in [100., 640., 1200.] {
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
                let y = 82. + 38. * slot as f32 + 6.;
                let p = ui.layer().pixel((x * zoom) as u32, (y * zoom) as u32);
                p.unwrap().red() == 0x6f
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
