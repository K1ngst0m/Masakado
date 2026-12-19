//! Burroughs keeps the old order through the purchase flash. The new
//! unlocks arrive with the next interactive list, including after sorting.
use super::*;
use crate::pages::Apps;

impl Ui {
    pub(super) fn apps(&mut self, v: &Apps) {
        self.balance("Burroughs App", "AP", v.points);
        let modal = matches!(v.mode, 4 | 7);
        let active = v.mode == 3;
        let step = if modal { 36 } else { 48 };
        let start = v.start as usize;
        let selected = &v.rows[v.row];
        self.align(
            [622, 7, 218, 43],
            PAPER,
            28.,
            &format!("{} / {}", start + v.row + 1, v.count),
            1.,
        );
        self.rect([59, 72, 706, 36], 0xffa400, 255);
        self.align([103, 72, 395, 36], INK, 28., "Name", 0.);
        self.align([585, 72, 169, 36], INK, 26., "Point Cost", 1.);
        for focus in [false, true] {
            for (i, a) in v
                .rows
                .iter()
                .enumerate()
                .filter(|(i, _)| (*i == v.row) == focus)
            {
                let lift = if active {
                    (self.motion.lift(i) * 15.).round() as i32
                } else {
                    0
                };
                let x = 59 - lift;
                let y = 108 + i as i32 * step;
                let area = [x, y, 706 + lift, step - 1];
                let chosen = focus && (active || v.mode == 5);
                self.rect(area, if chosen { 0x030407 } else { 0xeae9eb }, 255);
                if !chosen {
                    self.art
                        .sprite(&mut self.canvas, "partypanel", 2, 0, area, 0.13);
                } else {
                    self.rect([x, y, 5, step - 1], LIME, 255);
                }
                self.rect([x + 11, y + (step - 30) / 2, 30, 30], INK, 255);
                self.art.sprite(
                    &mut self.canvas,
                    "icon",
                    1,
                    a.icon,
                    [x + 12, y + (step - 28) / 2, 28, 28],
                    1.,
                );
                let fg = if chosen {
                    LIME
                } else if a.owned {
                    0x006532
                } else {
                    INK
                };
                self.align([x + 47, y, 463, step - 1], fg, 32., &a.name, 0.);
                let cost = if a.owned {
                    "Bought".to_owned()
                } else {
                    a.cost.to_string()
                };
                self.rect(
                    [613, y + 4, 145, step - 9],
                    if a.owned { 0x127215 } else { 0x151316 },
                    255,
                );
                self.align(
                    [617, y, 135, step - 1],
                    if a.owned {
                        LIME
                    } else if u32::from(a.cost) > v.points {
                        0xff9369
                    } else {
                        PAPER
                    },
                    28.,
                    &cost,
                    1.,
                );
                if active {
                    self.hits.push((area, Intent::Move(start + i)))
                }
            }
        }
        if !active && v.mode != 5 {
            self.rect([59, 108, 706, v.rows.len() as i32 * step], INK, 110);
        }
        let x = 818;
        let w = 404;
        if let Some(row) = v.sort {
            self.rect([x, 72, w, 38], 0xffa400, 255);
            self.text([x, 72, w, 38], INK, 29., "Sort");
            for (i, text) in ["Type", "Obtained Points", "Obtained", "Alphabetic"]
                .iter()
                .enumerate()
            {
                self.destination([x, 110 + 52 * i as i32, w, 52], text, i, i == row, true);
            }
            self.travel_help([x, 340, w, 86], &v.help);
            self.actions(&[Action(Pad::B, "Back"), Action(Pad::A, "OK")]);
        } else {
            self.rect([x, 72, w, 48], 0x040608, 239);
            self.align([x + 5, 72, w - 10, 48], LIME, 33., &selected.name, 0.);
            self.rect([x, 120, w, 3], 0xffa400, 255);
            let mut line = String::new();
            let mut top = 131;
            for word in v.help.iter().flat_map(|s| s.split_whitespace()) {
                if line.chars().count() + 1 + word.chars().count() > 29 && !line.is_empty() {
                    self.align([x, top, w, 34], PAPER, 28., &line, 0.);
                    top += 34;
                    line.clear();
                }
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
            }
            self.align([x, top, w, 34], PAPER, 28., &line, 0.);
            if let Some((rows, row)) = &v.confirm {
                for (i, label) in rows.iter().enumerate() {
                    self.destination([x, 327 + 53 * i as i32, w, 53], label, i, i == *row, true);
                }
                self.actions(&[
                    Action(Pad::R, "Hide text"),
                    Action(Pad::B, "Cancel"),
                    Action(Pad::A, "OK"),
                ]);
            } else if modal {
                self.actions(&[Action(Pad::A, "Next")]);
            } else if active {
                let keys = [
                    Action(Pad::X, "Sort"),
                    Action(Pad::B, "Back"),
                    Action(Pad::A, "Buy"),
                ];
                self.actions_at(
                    &keys[..if selected.owned || u32::from(selected.cost) > v.points {
                        2
                    } else {
                        3
                    }],
                    x + w,
                    543,
                );
            }
        }
        if modal {
            // Keep the original voiced line and its live advance indicator.
            // Only this part of the original scene should show through.
            self.canvas.data_mut()[474 * 1280 * 4..].fill(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::App;
    use zakuro_core::services::hid::InputState;

    #[test]
    fn list_and_prompt_never_share_a_target() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut v = Apps {
            points: 66,
            start: 2,
            count: 12,
            mode: 3,
            sort: None,
            confirm: None,
            help: Default::default(),
            row: 9,
            rows: (0..10)
                .map(|i| App {
                    name: i.to_string(),
                    icon: 41,
                    owned: false,
                    cost: 20,
                })
                .collect(),
        };
        let p = |x: f32, y: f32| (x / 1280., y / 720.);
        let row = p(180., 555.);
        let buy = p(1200., 559.);
        let yes = p(1010., 355.);
        ui.update(&View::Apps(v.clone()), 1, None);
        assert_eq!(ui.hit(row, false), Some(Intent::Move(11)));
        assert_eq!(ui.hit(buy, false), Some(Intent::Key(Pad::A)));
        v.mode = 4;
        ui.update(&View::Apps(v.clone()), 2, None);
        for point in [row, buy, yes] {
            assert_eq!(ui.hit(point, false), None);
        }
        v.confirm = Some((vec!["Purchase".into(), "Cancel".into()], 0));
        let prompt = View::Apps(v.clone());
        ui.update(&prompt, 3, None);
        assert_eq!(ui.hit(p(200., 217.), false), None);
        let mut input = InputState::default();
        crate::controls::Controls::default().apply(&prompt, &mut input, ui.hit(yes, false));
        assert_eq!(input.buttons, Pad::A);
        v.confirm = None;
        v.mode = 5;
        v.rows[9].owned = true;
        ui.update(&View::Apps(v.clone()), 4, None);
        assert!(ui.hits.is_empty());
        v.mode = 3;
        ui.update(&View::Apps(v.clone()), 5, None);
        assert!(!ui
            .hits
            .iter()
            .any(|(_, intent)| *intent == Intent::Key(Pad::A)));
        v.rows[9].owned = false;
        v.points = 16;
        ui.update(&View::Apps(v), 6, None);
        assert!(!ui
            .hits
            .iter()
            .any(|(_, intent)| *intent == Intent::Key(Pad::A)));
    }
}
