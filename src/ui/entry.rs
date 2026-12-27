//! The entry grid and the Gauntlet use separate sheets in IV.
use super::*;

fn key_rect(i: usize) -> Box2 {
    let n = i as i32;
    if i < 90 {
        let col = n % 15;
        [174 + col * 60 + col / 5 * 18, 404 + n / 15 * 41, 56, 38]
    } else {
        [384 + (n - 90) * 174, 662, 164, 48]
    }
}

impl Ui {
    // The line above the keyboard follows the guest window by three display
    // ticks on both edges of Hide text. The keyboard itself stays interactive.
    pub(super) fn sample_name_prompt(&mut self, visible: Option<bool>) {
        let before = self.name_prompt[0];
        if let Some(visible) = visible {
            self.name_prompt.rotate_left(1);
            self.name_prompt[3] = visible;
        } else {
            self.name_prompt.fill(false);
        }
        self.hints_changed |= before != self.name_prompt[0];
    }

    pub(super) fn name_entry(&mut self, keys: &[String], row: usize) {
        // Preserve the guest's animated edit cursor and full-width name above.
        self.rect([0, 346, 1280, 374], 0, 255);
        self.rect([0, 346, 1280, 3], 0x969696, 255);
        self.art
            .sprite(&mut self.canvas, "entry", 0, 23, [153, 363, 240, 20], 1.);
        if self.name_prompt[0] {
            self.iv_text([362, 357, 556, 30], 0xffffff, "Enter a name.", 0.5);
        }
        self.actions_at(
            &[
                Action(Pad::R, "Hide text"),
                Action(Pad::B, "Delete"),
                Action(Pad::Y, "End"),
                Action(Pad::A, "OK"),
            ],
            1128,
            350,
        );
        // The horizontal green stripes continue through the empty keys.
        self.rect([148, 392, 984, 328], 0xc6eea3, 255);
        for y in (392..720).step_by(4) {
            self.rect([148, y, 984, 2], 0x99c778, 255);
        }
        self.rect([148, 651, 984, 3], 0x537f2b, 255);
        for (i, label) in keys.iter().enumerate() {
            let area = key_rect(i);
            let [x, y, w, h] = area;
            let selected = i == row && !label.is_empty();
            if i < 90 {
                self.rect(area, if selected { 0 } else { 0xffffff }, 255);
                if !label.is_empty() {
                    self.iv_text(
                        [x, y + 4, w, 30],
                        if selected { 0xaaff00 } else { 0 },
                        label,
                        0.5,
                    );
                }
            } else {
                self.rect([x + 2, y + 2, w, h], 0x426814, 255);
                self.rect(area, if selected { 0 } else { 0xf1ffe1 }, 255);
                if selected {
                    self.rect([x + 3, y + 3, w - 6, h - 6], 0xaaff00, 255);
                }
                if !self.art.sprite(
                    &mut self.canvas,
                    "entry",
                    0,
                    41 + (i - 90) as u16,
                    [x + 28, y + 4, 108, 40],
                    1.,
                ) {
                    self.iv_text([x, y + 9, w, 30], 0, label, 0.5);
                }
            }
            if !label.is_empty() {
                self.hits.push((area, Intent::Name(i)));
            }
        }
    }

    pub(super) fn engage(&mut self, phase: u32) {
        // Keep the icon above the central monk and his dialogue.
        if phase == 5 {
            self.rect([370, 96, 540, 108], 0xffa000, 255);
            self.rect([370, 105, 540, 90], 0, 255);
            if !self
                .art
                .sprite(&mut self.canvas, "event", 0, 48, [499, 121, 282, 58], 1.)
            {
                self.iv_text([370, 128, 540, 45], 0xffef9d, "Engaged", 0.5);
            }
            return;
        }
        for (i, x, y) in [(5, 505, 0), (6, 640, 0), (7, 505, 106), (8, 640, 106)] {
            self.art
                .sprite(&mut self.canvas, "event", 0, i, [x, y, 135, 106], 0.66);
        }
        let active = phase == 1;
        let button = [571, 37, 138, 138];
        if self.art.sprite(
            &mut self.canvas,
            "event",
            0,
            if active { 17 } else { 18 },
            button,
            1.,
        ) {
            self.art
                .sprite(&mut self.canvas, "event", 0, 19, [604, 63, 72, 72], 1.);
            self.art
                .sprite(&mut self.canvas, "event", 0, 20, [574, 140, 132, 42], 1.);
        } else {
            self.rect(button, 0xaaee00, 255);
            self.iv_text(button, 0, "Engage", 0.5);
        }
        let strip = [506, 189, 268, 43];
        self.rect(strip, 0, 246);
        if active {
            self.art
                .sprite(&mut self.canvas, "buttonhelp", 0, 2, [525, 194, 82, 33], 1.);
            if !self.button_glyph(self.key(Pad::A), [525, 194, 82, 33], 0, false) {
                self.iv_name([525, 199, 82, 22], 0, self.key(Pad::A), 0.5);
            }
            self.iv_text([615, 195, 146, 30], 0xffffff, "Engage", 0.5);
            self.hits.push((button, Intent::Engage));
            self.hits.push((strip, Intent::Engage));
        } else if !self
            .art
            .sprite(&mut self.canvas, "event", 0, 30, [570, 191, 117, 40], 1.)
        {
            self.iv_text(strip, 0xffac00, "Engaging", 0.5);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hide_text_repaints_only_on_presented_edges_and_keeps_the_grid_live() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let page = View::Name {
            keys: vec!["A".into(); 93],
            row: 0,
            phase: 2,
        };
        let [x, y, w, h] = key_rect(7);
        let point = ((x + w / 2) as f32 / 1280., (y + h / 2) as f32 / 720.);
        for tick in 0..18 {
            let before = ui.revision;
            ui.sample_name_prompt(Some(!(6..11).contains(&tick)));
            ui.update(&page, tick, None);
            assert_eq!(ui.revision != before, matches!(tick, 0 | 3 | 9 | 14));
            assert_eq!(ui.name_prompt[0], matches!(tick, 3..=8 | 14..));
            assert_eq!(ui.hit(point, false), Some(Intent::Name(7)));
        }
        ui.sample_name_prompt(None);
        assert_eq!(ui.name_prompt, [false; 4]);
    }

    #[test]
    fn typing_across_groups_preserves_all_six_letters_and_releases_each() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut c = crate::controls::Controls::default();
        let page = View::Name {
            keys: vec!["A".into(); 93],
            row: 0,
            phase: 2,
        };
        ui.update(&page, 1, None);
        // Erawan, including a repeated letter. Click faster than the entry
        // task can poll and check both the keyboard hit and guest contact.
        let indices = [4, 52, 5, 67, 5, 38];
        let points = [
            (96, 55),
            (160, 115),
            (120, 55),
            (160, 135),
            (120, 55),
            (180, 95),
        ];
        for tick in 0..38 {
            let click = indices.get(tick).and_then(|&i| {
                let [x, y, w, h] = key_rect(i);
                ui.hit(
                    ((x + w / 2) as f32 / 1280., (y + h / 2) as f32 / 720.),
                    false,
                )
            });
            let mut input = Default::default();
            c.apply(&page, &mut input, click);
            assert_eq!(
                input.touch,
                points.get(tick / 6).copied().filter(|_| tick % 6 < 3)
            );
            assert!(input.buttons.is_empty());
        }
    }

    #[test]
    fn text_uses_the_live_grid_and_queues_backspace_and_end_after_the_last_letter() {
        let mut keys = vec![String::new(); 93];
        keys[4] = "E".into();
        keys[67] = "w".into();
        let view = View::Name {
            keys,
            row: 0,
            phase: 2,
        };
        let mut controls = crate::controls::Controls::default();
        let mut ui = Ui::new(None, 1.6).unwrap();
        ui.update(&view, 1, None);
        assert_eq!(ui.key(Pad::Y), "Enter");
        assert_eq!(ui.key(Pad::B), "Bksp");
        let strokes = [
            (Some((96, 55)), Pad::empty()),
            (Some((160, 135)), Pad::empty()),
            (Some((160, 135)), Pad::empty()),
            (None, Pad::B),
            (Some((100, 204)), Pad::empty()),
            (None, Pad::Y),
        ];
        for (n, stroke) in strokes.into_iter().enumerate() {
            for tick in 0..6 {
                let mut input = Default::default();
                let typed = if (n, tick) == (0, 0) {
                    "Eww☃\u{8} \n"
                } else {
                    ""
                };
                controls.apply_with_text(&view, &mut input, None, typed);
                let expected = if tick < 3 {
                    stroke
                } else {
                    (None, Pad::empty())
                };
                assert_eq!((input.touch, input.buttons), expected);
            }
        }
        let pad = crate::desktop::Legends::default();
        ui.update(&view, 2, Some(pad));
        assert_eq!(ui.key(Pad::Y), ui.bindings.legend(Pad::Y, Some(pad)));
        ui.update(&View::Hidden, 3, None);
        assert_eq!(ui.key(Pad::Y), "Y");
    }

    #[test]
    fn keyboard_queue_expires_on_confirmation_or_physical_input() {
        let mut c = crate::controls::Controls::default();
        let page = |phase| View::Name {
            keys: vec!["A".into(); 93],
            row: 0,
            phase,
        };
        for physical in [false, true] {
            for (n, x) in [(90, 100), (91, 160), (92, 220)] {
                let mut input = Default::default();
                c.apply(&page(2), &mut input, Some(Intent::Name(n)));
                assert_eq!(input.touch, Some((x, 204)));
                c.apply(&page(2), &mut Default::default(), Some(Intent::Name(0)));
                input = Default::default();
                if physical {
                    input.buttons = Pad::Y;
                }
                c.apply(&page(if physical { 2 } else { 4 }), &mut input, None);
                assert!(input.touch.is_none());
                assert_eq!(input.buttons, if physical { Pad::Y } else { Pad::empty() });
                for _ in 0..8 {
                    input = Default::default();
                    c.apply(&page(2), &mut input, None);
                    assert!(input.touch.is_none() && input.buttons.is_empty());
                }
            }
        }
    }

    #[test]
    fn blank_keys_and_finished_gauntlet_have_no_pointer_action() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut keys = vec!["A".to_owned(); 93];
        keys[76].clear();
        ui.update(
            &View::Name {
                keys,
                row: 0,
                phase: 2,
            },
            1,
            None,
        );
        for i in [0, 14, 75, 76, 90, 91, 92] {
            let [x, y, w, h] = key_rect(i);
            let p = ((x + w - 1) as f32 / 1280., (y + h - 1) as f32 / 720.);
            assert_eq!(ui.hit(p, false), (i != 76).then_some(Intent::Name(i)));
        }
        for phase in 1..=5 {
            ui.update(&View::Engage(phase), 2 + u64::from(phase), None);
            assert_eq!(
                ui.hit((0.5, 0.15), false),
                (phase == 1).then_some(Intent::Engage)
            );
            assert_eq!(
                ui.hit((0.5, 0.29), false),
                (phase == 1).then_some(Intent::Engage)
            );
        }
    }
}
