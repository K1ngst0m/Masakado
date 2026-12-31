use super::*;
use crate::change::SkillChange;

impl Ui {
    pub(super) fn change_skill(&mut self, v: &SkillChange) {
        // Leave the central portrait and the entire dialogue band untouched.
        let width = self.skill_column_width(100);
        let left = 18;
        let right = 1280 - left - width;
        let bottom = 424;
        let step = 41;
        let n = v.old.len();
        let top = bottom - step * n as i32;
        let heading = if v.learning && v.inspect {
            "Select skill to discard"
        } else {
            "Skills"
        };
        self.column_title([left, top - 41, width, 36], heading, "");
        self.column_paper([left, top - 5, width, bottom - top + 5]);
        self.column_rows([left, top, width], step, n as i32, n as i32);
        // The raised row reaches over the edge of these.
        for (x, s) in [left, right].into_iter().zip(&v.help) {
            if !s.is_empty() {
                let lines = description(s);
                let lines = lines.each_ref().map(|line| line.as_ref());
                self.column_help([x, bottom, width, 61], &lines);
            }
        }
        let picked = |i: &usize| *i == v.focus;
        for i in (0..n).filter(|i| !picked(i)).chain((0..n).filter(picked)) {
            let on = picked(&i);
            let b = [left, top + step * i as i32, width, step];
            if Some(i) == v.source {
                // The skill that is to change.
                self.rect([left + 6, b[1] + 2, width - 12, step - 4], 0xffc659, 255);
                self.rect([left, b[1], 6, step], 0xffa400, 255);
            }
            self.column_row(&v.old[i], b, on, if on { 0xffffff } else { 0 }, false);
            if v.inspect {
                self.hits.push((b, Intent::Move(i)));
            }
        }
        if !v.future.is_empty() {
            // Keep the unanswered moves outside the Yes/No and skill click regions.
            let y = bottom - step - 41 - 42;
            self.column_paper([right, y, width, 42]);
            let count = v.future.len() as i32;
            let offset = if count <= 4 {
                let legend = 168.min(width - 46 * count);
                self.iv_name(
                    [right + 16, y + 11, legend - 20, 22],
                    0,
                    "Learnable Skills",
                    0.,
                );
                legend
            } else {
                0
            };
            let area = [right + offset, y + 4, width - offset, 34];
            self.to_come(area, &v.future, count);
        }
        if let Some(proposed) = &v.new {
            let b = [right, bottom - step, width, step];
            let title = if v.learning {
                "New Skill"
            } else {
                "Changed Skill"
            };
            self.column_title([right, bottom - step - 41, width, 36], title, "");
            self.column_paper([right, bottom - step - 5, width, step + 5]);
            let on = v.focus == n;
            self.column_row(proposed, b, on, if on { 0xffffff } else { 0 }, false);
            if v.inspect {
                self.hits.push((b, Intent::Move(n)));
            }
        }
        self.actions_at(&v.keys, 1258, 18);
        if let Some((rows, row)) = &v.answers {
            self.skill_answers(rows, *row);
        }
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
        assert_eq!(ui.hit(point(100., 101.), false), Some(Intent::Move(0)));
        assert_eq!(ui.hit(point(100., 409.), false), Some(Intent::Move(7)));
        let intent = ui.hit(point(1080., 409.), false);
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
            let edge = 640 - preview.viewport[1] * 100 / 240;
            for (x, expected) in [
                (edge - 4, Some(Intent::Move(7))),
                (edge + 4, None),
                (1280 - edge - 4, None),
                (1280 - edge + 4, Some(Intent::Move(8))),
            ] {
                assert_eq!(preview.hit(point(x as f32, 409.), false), expected);
            }
        }
        ui.update(&browse, 2, None);
        assert!(ui.hit(point(1090., 320.), false).is_none());
        let mut i = InputState::default();
        ctl.apply(&browse, &mut i, ui.hit(point(1080., 409.), false));
        assert_eq!(i.buttons, Pad::DOWN);
        v.inspect = false;
        let message = View::SkillChange(v.clone());
        ui.update(&message, 3, None);
        assert!(ui.hits.is_empty());
        v.answers = Some((vec!["Yes".into(), "No".into()], 0));
        let modal = View::SkillChange(v);
        ui.update(&modal, 4, None);
        assert!(ui.hit(point(100., 409.), false).is_none());
        assert!(ui.hit(point(1080., 409.), false).is_none());
        assert!(ui.hit(point(990., 111.), false).is_none());
        assert_eq!(ui.hit(point(1100., 165.), false), Some(Intent::Choice(1)));
        let mut next = InputState::default();
        ctl.apply(&modal, &mut next, None);
        assert!(next.buttons.is_empty());
        ctl.apply(&modal, &mut next, ui.hit(point(1100., 165.), false));
        assert_eq!(next.buttons, Pad::DOWN);
    }
}
