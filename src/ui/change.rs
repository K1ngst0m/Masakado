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
        self.mido_header(left, top - 36, width, heading, "");
        for (i, e) in v.old.iter().enumerate() {
            let on = i == v.focus;
            let x = left
                - if v.answers.is_none() {
                    (self.motion.lift(i) * 10.).round() as i32
                } else {
                    0
                };
            let y = top + step * i as i32;
            let b = [x, y, left + width - x, step];
            self.move_row(e, b, on);
            if Some(i) == v.source {
                self.rect([x, y, 5, step], 0xffa800, 255);
                self.rect([x, y + step - 2, left + width - x, 2], 0xffa800, 255);
            }
            if v.inspect {
                self.hits.push((b, Intent::Move(i)));
            }
        }
        if !v.future.is_empty() {
            // Keep the unanswered moves outside the Yes/No and skill click regions.
            let y = bottom - step - 36 - 42;
            self.silver_paper([right, y, width, 42]);
            let offset = if v.future.len() <= 4 {
                let legend = 168.min(width - 42 * v.future.len() as i32);
                self.iv_name(
                    [right + 7, y + 10, legend - 8, 22],
                    0,
                    "Learnable Skills",
                    0.,
                );
                legend
            } else {
                0
            };
            let cell = ((width - offset) / v.future.len() as i32).min(56);
            let size = (cell - 16).clamp(1, 24);
            for (i, icon) in v.future.iter().enumerate() {
                let x = right + offset + i as i32 * cell + (cell - size - 16) / 2;
                if let Some(icon) = icon {
                    self.art.sprite(
                        &mut self.canvas,
                        "icon",
                        1,
                        *icon,
                        [x, y + (42 - size) / 2, size, size],
                        1.,
                    );
                }
                self.iv_name([x + size, y + 10, 16, 22], 0, "?", 0.5);
            }
        }
        if let Some(proposed) = &v.new {
            let b = [right, bottom - step, width, step];
            self.mido_header(
                right,
                bottom - step - 36,
                width,
                if v.learning {
                    "New Skill"
                } else {
                    "Changed Skill"
                },
                "",
            );
            self.move_row(proposed, b, v.focus == n);
            if v.inspect {
                self.hits.push((b, Intent::Move(n)));
            }
        }
        for (x, s) in [left, right].into_iter().zip(&v.help) {
            if s.is_empty() {
                continue;
            }
            self.rect([x, bottom, width, 54], INK, 247);
            let (first, second) = description(s);
            if let Some(line) = second {
                let color = if line.starts_with("Target:") {
                    GOLD
                } else {
                    PAPER
                };
                self.iv_name([x + 6, bottom + 2, width - 12, 23], PAPER, &first, 0.);
                self.iv_name([x + 6, bottom + 28, width - 12, 23], color, line, 0.);
            } else {
                self.align([x + 3, bottom, width - 6, 54], PAPER, 24., &first, 0.);
            }
        }
        self.actions_at(&v.keys, 1258, 18);
        if let Some((rows, row)) = &v.answers {
            self.skill_answers(rows, *row);
        }
    }
}

// Active attacks may put an ailment before Target on the second line.
// Passive skills instead need both original lines for the effect and limits.
fn description(text: &str) -> (std::borrow::Cow<'_, str>, Option<&str>) {
    if let Some(i) = text.find("Target:") {
        return (
            text[..i].trim().replace('\n', "  ").into(),
            Some(&text[i..]),
        );
    }
    match text.trim().split_once('\n') {
        Some((first, rest)) => (first.trim().into(), Some(rest.trim())),
        None => (text.trim().into(), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{battle::Entry, controls::Controls};
    use zakuro_core::services::hid::InputState;
    #[test]
    fn compare_effects_without_losing_the_stock_exception_or_ailment() {
        let (a, b) = description(
            "Recover some HP after walking a certain\ndistance. Inactive when in the stock.",
        );
        assert_eq!(a, "Recover some HP after walking a certain");
        assert_eq!(b, Some("distance. Inactive when in the stock."));
        let (a, b) = description("Weak Gun attack\nInflicts Sleep. Target: 1 enemy");
        assert_eq!(a, "Weak Gun attack  Inflicts Sleep.");
        assert_eq!(b, Some("Target: 1 enemy"));
        assert_eq!(description("Resist Ice").1, None);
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
