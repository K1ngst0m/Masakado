//! The app list retains the old order and lights the purchased line until
//! Burroughs publishes the newly unlocked options. Only mode 3 takes clicks.
use super::*;
use crate::pages::Apps;

// Purchase brightness reaches the bottom display four ticks after
// publication. Keep that delay off AP, ownership and command availability.
#[derive(Default)]
pub(super) struct Flash {
    history: [u8; 4],
    intensity: u8,
}
impl Flash {
    pub(super) fn sample(&mut self, frame: u64, value: Option<f32>) -> bool {
        let old = self.intensity;
        if let Some(alpha) = value {
            self.intensity = std::mem::replace(
                &mut self.history[frame as usize % 4],
                (alpha.clamp(0., 1.) * 255.).round() as u8,
            );
        } else {
            *self = Self::default();
        }
        old != self.intensity
    }
}

impl Ui {
    fn app_header(&mut self, points: u32) {
        self.canvas
            .data_mut()
            .copy_from_slice(self.panel.backdrop.data());
        self.rect([42, 13, 1196, 47], 0x777777, 255);
        self.rect([42, 13, 627, 47], 0, 255);
        for i in 0..24 {
            self.rect([669, 13 + i, i + 1, 47 - 2 * i], 0, 255);
        }
        self.iv_name([71, 22, 487, 31], 0xffaf00, "Burroughs App", 0.);
        self.iv_name([742, 23, 300, 29], 0x151515, "Remaining AP", 0.);
        self.iv_number([1045, 20, 164, 34], 0xffffff, &points.to_string(), 1.);
        self.rect([42, 60, 1196, 34], 0xffa000, 255);
        self.iv_text([164, 62, 400, 30], 0, "Name", 0.);
        self.iv_text([928, 62, 231, 30], 0, "Point Cost", 0.5);
    }

    fn app_sort(&mut self, row: usize) {
        self.rect([42, 13, 1196, 580], 0, 152);
        self.silver_paper([394, 164, 492, 270]);
        self.rect([394, 164, 492, 38], 0xffa000, 255);
        self.iv_text([394, 168, 492, 30], 0, "Sort", 0.5);
        for focus in [false, true] {
            for (i, label) in ["Type", "Obtained Points", "Obtained", "Alphabetic"]
                .iter()
                .enumerate()
                .filter(|(i, _)| (*i == row) == focus)
            {
                let lift = (self.motion.lift(i) * 7.).round() as i32;
                let y = 209 + i as i32 * 54;
                let b = [400 - 2 * lift, y - lift, 480 + 4 * lift, 54 + 2 * lift];
                if focus {
                    self.rect(b, 0, 255);
                    self.rect([b[0], y + 50 + lift, b[2], 4], 0xcc0000, 255);
                } else {
                    self.rect([400, y + 53, 480, 1], 0x444444, 255);
                }
                let h = if focus { 36 } else { 31 };
                self.iv_text(
                    [404, y + (54 - h) / 2, 472, h],
                    if focus { 0xffffff } else { 0 },
                    label,
                    0.5,
                );
                self.hits.push((b, Intent::Move(i)));
            }
        }
    }

    pub(super) fn apps(&mut self, v: &Apps) {
        let active = v.mode == 3;
        let modal = matches!(v.mode, 4 | 7);
        let purchased = v.mode == 5;
        let step = if modal { 36 } else { 48 };
        let start = v.start as usize;
        self.app_header(v.points);
        self.silver_paper([42, 94, 1196, step * 10 + 19]);
        for i in 0..10 {
            let y = 103 + i * step;
            self.rect([85, y + step - 1, 1069, 1], 0x555555, 255);
            self.rect([85, y + step, 1069, 1], 0xffffff, 255);
        }
        for focus in [false, true] {
            for (i, a) in v
                .rows
                .iter()
                .enumerate()
                .filter(|(i, _)| (*i == v.row) == focus)
            {
                let lift = if active {
                    (self.motion.lift(i) * 7.).round() as i32
                } else {
                    0
                };
                let x = 92 - 5 * lift;
                let mid = 103 + i as i32 * step + step / 2;
                let area = [x, mid - step / 2 - lift, 1158 - x, step + 2 * lift];
                let chosen = focus && active;
                let glow = self.app_flash.intensity;
                let flash = focus && purchased && glow != 0;
                let expensive = u32::from(a.cost) > v.points;
                if chosen {
                    self.rect(area, 0, 255);
                    self.rect([x, area[1] + area[3] - 4, area[2], 4], 0xc80000, 255);
                } else if flash {
                    self.rect(
                        [49, mid - step / 2, 1182, step],
                        0xfffff8,
                        glow.saturating_mul(2),
                    );
                    for k in 0..10 {
                        for y in [mid - step / 2 - 10 + k, mid + step / 2 + 9 - k] {
                            self.rect(
                                [49, y, 1182, 1],
                                0xe7ff7a,
                                (u16::from(glow) * 12 * k as u16 / 255) as u8,
                            );
                        }
                    }
                }
                let icon = if chosen {
                    40
                } else if modal {
                    28
                } else {
                    34
                };
                self.art.sprite(
                    &mut self.canvas,
                    "icon",
                    1,
                    a.icon,
                    [x + 8, mid - icon / 2, icon, icon],
                    1.,
                );
                let color = match (a.owned, expensive, chosen, flash) {
                    (true, _, _, true) => 0x488200,
                    (true, _, true, _) => 0x87ff00,
                    (true, _, _, _) => 0x007e08,
                    (_, true, true, _) => 0xa0a0a0,
                    (_, true, _, _) => 0x606060,
                    (_, _, true, _) => 0xffffff,
                    _ => 0,
                };
                let h = if chosen {
                    39
                } else if modal {
                    25
                } else {
                    31
                };
                self.iv_text([x + icon + 14, mid - h / 2, 800, h], color, &a.name, 0.);
                let badge = if modal { 29 } else { 39 };
                if a.owned {
                    self.rect(
                        [943, mid - badge / 2, 198, badge],
                        if flash {
                            let t = u32::from(glow);
                            ((105 * t / 255) << 16) | ((128 + t).min(255) << 8) | (32 * t / 255)
                        } else {
                            0x008000
                        },
                        255,
                    );
                    self.iv_name(
                        [949, mid - 12, 186, 25],
                        if flash && glow >= 64 {
                            0x163200
                        } else {
                            0xc0ff28
                        },
                        "Bought",
                        0.5,
                    );
                } else {
                    self.rect(
                        [972, mid - badge / 2, 142, badge],
                        if chosen { 0 } else { 0x373737 },
                        255,
                    );
                    self.iv_number(
                        [982, mid - (badge - 6) / 2, 121, badge - 6],
                        if expensive { 0xff1212 } else { 0xffffff },
                        &a.cost.to_string(),
                        1.,
                    );
                }
                if active {
                    self.hits.push((area, Intent::Move(start + i)));
                }
            }
        }
        self.scroll_track(
            [1174, 114, 36, step * 10 - 21],
            start,
            v.rows.len(),
            v.count as usize,
        );
        if modal {
            self.rect([42, 13, 1196, 460], 0, 42);
            if let Some((rows, row)) = &v.confirm {
                self.rect([42, 170, 1196, 197], 0xffffff, 202);
                self.rect([42, 170, 1196, 4], 0, 255);
                self.rect([42, 363, 1196, 4], 0, 255);
                for (i, label) in rows.iter().enumerate() {
                    let y = 201 + 68 * i as i32;
                    let b = [42, y, 1196, 68];
                    if i == *row {
                        self.rect(b, 0, 255);
                        for j in 0..15 {
                            self.rect([198 + j, y + 19 + j, 1, 30 - 2 * j], 0x97ff00, 255);
                        }
                    }
                    self.iv_text(
                        [244, y + 15, 960, 38],
                        if i == *row { 0x95ff00 } else { 0 },
                        label,
                        0.,
                    );
                    self.hits.push((b, Intent::Move(i)));
                }
                self.actions(&[
                    Action(Pad::R, "Hide text"),
                    Action(Pad::B, "Cancel"),
                    Action(Pad::A, "OK"),
                ]);
            } else {
                self.actions(&[Action(Pad::A, "Next")]);
            }
            // Scene::regions owns the voiced line and its advance marker.
            self.canvas.data_mut()[474 * 1280 * 4..].fill(0);
            return;
        }
        let help = v.help.join("\n");
        if let Some(row) = v.sort {
            self.app_sort(row);
            self.camp_help(&help, &[Action(Pad::B, "Back"), Action(Pad::A, "OK")]);
        } else {
            let keys = [
                Action(Pad::X, "Sort"),
                Action(Pad::B, "Back"),
                Action(Pad::A, "Buy"),
            ];
            let selected = &v.rows[v.row];
            let n = if !active {
                0
            } else if selected.owned || u32::from(selected.cost) > v.points {
                2
            } else {
                3
            };
            self.camp_help(&help, &keys[..n]);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::App;
    use zakuro_core::services::hid::InputState;

    #[test]
    fn purchase_light_follows_display_ticks_and_expires_on_exit() {
        let mut fx = Flash::default();
        for (tick, level) in [0., 0.2, 0.4, 1., 0.5, 0.1, 0.].into_iter().enumerate() {
            fx.sample(tick as u64, Some(level));
            assert_eq!(fx.intensity, [0, 0, 0, 0, 0, 51, 102][tick]);
        }
        assert!(fx.sample(7, None));
        for tick in 8..12 {
            assert!(!fx.sample(tick, Some(0.)));
        }
    }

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
        let buy = p(1200., 695.);
        let yes = p(1010., 242.);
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
        // The wide prompt replaces the parent hit regions, including
        // the old left-hand list column and the option below the cursor.
        assert_eq!(ui.hit(p(200., 217.), false), Some(Intent::Move(0)));
        assert_eq!(ui.hit(p(200., 306.), false), Some(Intent::Move(1)));
        for point in [p(200., 131.), p(200., 377.), row, buy] {
            assert_eq!(ui.hit(point, false), None);
        }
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
        ui.update(&View::Apps(v.clone()), 6, None);
        assert!(!ui
            .hits
            .iter()
            .any(|(_, intent)| *intent == Intent::Key(Pad::A)));
        v.mode = 6;
        v.sort = Some(3);
        ui.update(&View::Apps(v), 7, None);
        for point in [row, buy, p(250., 236.)] {
            assert_eq!(ui.hit(point, false), None);
        }
        assert_eq!(ui.hit(p(648., 236.), false), Some(Intent::Move(0)));
        assert_eq!(ui.hit(p(648., 393.), false), Some(Intent::Move(3)));
    }
}
