use super::*;
use crate::change::SkillChange;

impl Ui {
    pub(super) fn change_skill(&mut self, v: &SkillChange) {
        // It follows the page with the new level, so its list stays in place.
        // What takes a place in it is below, as on the lower screen.
        let width = self.skill_column_width(116);
        let x = 1262 - width;
        let side @ [from, wide] = self.whisper_side([x, width]);
        let n = v.old.len();
        let offers = v.new.is_some() && !v.future.is_empty();
        let step = if offers { 36 } else { 38 };
        self.whisper_sheet(side, v.capacity.max(n), step);
        if v.learning && v.inspect {
            let title = "Select skill to discard";
            self.iv_text([x + 15, 47, width - 30, 27], 0xffa000, title, 0.);
        } else {
            self.iv_text([x + 15, 47, width - 110, 27], 0xffffff, &v.name, 0.);
            self.iv_text([x + width - 86, 47, 74, 27], 0xffa000, "Skills", 1.);
        }
        let mut next = 87 + 8 * step;
        // Any other offers of an evolution, on a single line.
        if offers {
            self.glass([from, next, wide, 30]);
            let count = v.future.len() as i32;
            let legend = match count {
                ..=4 => 168.min(width - 46 * count),
                _ => 0,
            };
            if legend > 0 {
                let area = [x + 15, next + 4, legend - 20, 22];
                self.iv_name(area, 0, "Learnable Skills", 0.);
            }
            let area = [x + legend, next, width - legend, 30];
            self.to_come(area, &v.future, count);
            next += 30;
        }
        let row = |i: usize| match i == n {
            true => [x, next + 29, width, 38],
            _ => [x, 82 + step * i as i32, width, step],
        };
        let foot = if v.new.is_some() {
            self.glass([from, next + 28, wide, 40]);
            let title = if v.learning {
                "New Skill"
            } else {
                "Changed Skill"
            };
            self.skill_band([x, next, width], title);
            next + 68
        } else {
            self.skills_to_come([x, next, width], &v.future)
        };
        // The question comes over the help, which makes room for it.
        let asks = self
            .popups
            .ask
            .level(v.answers.is_some(), popup::Popups::ASK)
            > 0;
        if !asks {
            let help = description(&v.help[usize::from(v.focus == n)]);
            self.help_box([from, foot, wide, 61]);
            self.column_lines([x, foot, width, 61], &help.each_ref().map(|s| s.as_ref()));
        }
        let all = v.old.iter().chain(&v.new).count();
        let picked = |i: &usize| *i == v.focus;
        for i in (0..all)
            .filter(|i| !picked(i))
            .chain((0..all).filter(picked))
        {
            let on = picked(&i);
            let entry = v.old.get(i).or(v.new.as_ref()).unwrap();
            // The two that change places are green, and nothing happens to the
            // others.
            let color = match (
                v.source.is_some_and(|s| i == s || i == n),
                v.source.is_some(),
                on,
            ) {
                (true, _, true) => destinations::GREEN,
                (true, ..) => 0x168400,
                (_, true, true) => 0x626064,
                (_, true, _) => 0x747274,
                (.., true) => 0xffffff,
                _ => 0,
            };
            let b = row(i);
            self.column_row(entry, b, on, color, true);
            if v.inspect {
                self.hits.push(([from, b[1], wide, b[3]], Intent::Move(i)));
            }
        }
        self.actions_at(&v.keys, 1262, 2);
        if let Some((rows, at)) = v.answers.as_ref().filter(|(rows, _)| rows.len() > 2) {
            return self.choice(rows, *at, None, false);
        }
        // Between the list and the message.
        self.whisper_answers(v.answers.as_ref(), foot, 5);
    }
}

// The two lines as the game breaks them. Should there be more, the second
// takes the rest.
fn description(text: &str) -> [std::borrow::Cow<'_, str>; 2] {
    match text.trim().split_once('\n') {
        Some((first, rest)) => [first.trim().into(), rest.trim().replace('\n', " ").into()],
        None => [text.trim().into(), "".into()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{battle::Entry, controls::Controls};
    use zakuro_core::services::hid::InputState;
    #[test]
    fn help_keeps_the_lines_of_the_game() {
        for (text, lines) in [
            (
                "Recover some HP after walking a certain\ndistance. Inactive when in the stock.",
                [
                    "Recover some HP after walking a certain",
                    "distance. Inactive when in the stock.",
                ],
            ),
            (
                "Weak Phys attack. High critical\nrate/low hit rate. Target: 1 enemy",
                [
                    "Weak Phys attack. High critical",
                    "rate/low hit rate. Target: 1 enemy",
                ],
            ),
            ("One\nTwo\nThree", ["One", "Two Three"]),
            ("Resist Ice", ["Resist Ice", ""]),
        ] {
            assert_eq!(description(text), lines);
        }
    }
    #[test]
    fn modal_owns_clicks_and_releases_confirm() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let entry = Entry {
            rank: 0,
            name: "A".into(),
            detail: "5 MP".into(),
            icon: None,
            id: None,
        };
        let mut v = SkillChange {
            name: "Gryphon".into(),
            capacity: 8,
            learning: false,
            future: Vec::new(),
            old: vec![entry.clone(); 8],
            new: Some(entry),
            source: Some(2),
            focus: 8,
            inspect: true,
            answers: None,
            help: Default::default(),
            keys: vec![],
        };
        let mut ctl = Controls::default();
        let mut i = InputState::default();
        let view = View::SkillChange(v.clone());
        ui.update(&view, 1, None);
        let point = |x: f32, y: f32| (x / 1280., y / 720.);
        assert_eq!(ui.hit(point(1080., 101.), false), Some(Intent::Move(0)));
        assert_eq!(ui.hit(point(1080., 367.), false), Some(Intent::Move(7)));
        assert_eq!(ui.hit(point(100., 101.), false), None);
        let intent = ui.hit(point(1080., 440.), false);
        assert_eq!(intent, Some(Intent::Move(8)));
        ctl.apply(&view, &mut i, intent);
        assert_eq!(i.buttons, Pad::A);
        v.learning = true;
        v.future = vec![Some(2), Some(10)];
        v.source = None;
        v.inspect = true;
        v.focus = 0;
        let browse = View::SkillChange(v.clone());
        for aspect in [1.6, 16. / 9., 21. / 9.] {
            let mut preview = Ui::new(None, aspect).unwrap();
            preview.update(&browse, 1, None);
            // The speaker in the middle stays free.
            let edge = 1262 - preview.skill_column_width(116);
            for (x, y, expected) in [
                (edge - 4, 352., None),
                (edge + 4, 352., Some(Intent::Move(7))),
                (edge - 4, 450., None),
                (edge + 4, 450., Some(Intent::Move(8))),
            ] {
                assert_eq!(preview.hit(point(x as f32, y), false), expected);
            }
        }
        ui.update(&browse, 2, None);
        // The moves still to come are no choice.
        assert!(ui.hit(point(1090., 390.), false).is_none());
        let mut i = InputState::default();
        ctl.apply(&browse, &mut i, ui.hit(point(1080., 450.), false));
        assert_eq!(i.buttons, Pad::DOWN);
        v.inspect = false;
        let message = View::SkillChange(v.clone());
        ui.update(&message, 3, None);
        assert!(ui.hits.is_empty());
        v.answers = Some((vec!["Yes".into(), "No".into()], 0));
        let modal = View::SkillChange(v);
        ui.update(&modal, 4, None);
        assert!(ui.hit(point(1080., 101.), false).is_none());
        assert!(ui.hit(point(1080., 440.), false).is_none());
        let second = ui.hits.iter().find(|(_, to)| *to == Intent::Choice(1));
        let [x, y, w, h] = second.unwrap().0;
        let answer = point((x + w / 2) as f32, (y + h / 2) as f32);
        assert_eq!(ui.hit(answer, false), Some(Intent::Choice(1)));
        let mut next = InputState::default();
        ctl.apply(&modal, &mut next, None);
        assert!(next.buttons.is_empty());
        ctl.apply(&modal, &mut next, ui.hit(answer, false));
        assert_eq!(next.buttons, Pad::DOWN);
    }
}
