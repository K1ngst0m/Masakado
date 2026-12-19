//! Title and Sound share the same silver backdrop under the original logo.
use super::*;
impl Ui {
    pub(super) fn title_menu(
        &mut self,
        rows: &[String],
        row: usize,
        help: &str,
        audio: bool,
        levels: Option<[u8; 3]>,
    ) {
        if audio {
            self.silver_paper([286, 361, 708, 281]);
            self.rect([286, 361, 708, 34], 0, 255);
            self.iv_name([302, 367, 210, 22], 0xffa900, "Sound", 0.);
            for (i, label) in rows.iter().enumerate() {
                let active = i == row;
                let y = 398 + i as i32 * 80;
                self.rect(
                    [298, y, 684, 76],
                    if active { 0xf9ffc6 } else { 0xececef },
                    216,
                );
                self.rect([298, y, 684, 31], 0, 255);
                self.iv_name(
                    [315, y + 4, 452, 22],
                    if active { LIME } else { 0xffad00 },
                    label,
                    0.,
                );
                if let Some(n) = levels.and_then(|a| a.get(i).copied()) {
                    self.iv_name([315, y + 41, 56, 22], 0, "Min", 0.);
                    self.iv_name([908, y + 41, 56, 22], 0, "Max", 1.);
                    for j in 0..=10 {
                        let x = 390 + j * 50;
                        self.rect([x, y + 41, 2, 20], 0x686868, 221);
                    }
                    self.rect([390, y + 48, 502, 7], 0, 255);
                    self.rect([390, y + 50, 502, 3], 0xffffff, 255);
                    let x = 390 + i32::from(n) * 50;
                    self.rect([x - 6, y + 36, 13, 31], 0, 255);
                    self.rect([x - 3, y + 39, 7, 25], 0xffffff, 255);
                    if active {
                        for (left, key) in [(301, Pad::LEFT), (640, Pad::RIGHT)] {
                            self.hits.push(([left, y + 31, 339, 45], Intent::Key(key)));
                        }
                    }
                }
                if active {
                    self.actions_at(&[Action(Pad::X, "Reset")], 977, y - 4);
                } else {
                    self.hits.push((
                        [298, y, 684, 76],
                        Intent::Key(if i < row { Pad::UP } else { Pad::DOWN }),
                    ));
                }
            }
        } else {
            self.silver_paper([0, 566, 1280, 88]);
            for (i, label) in rows.iter().enumerate() {
                let x = 38 + i as i32 * 301;
                let on = row == i;
                let lift = (6. * self.motion.lift(i)).round() as i32;
                let area = [x, 580 - lift, 301, 62 + lift];
                if on {
                    self.rect([x + 15, area[1], 271, area[3]], 0, 255);
                    for dx in 0..15 {
                        let a = (dx * 17) as u8;
                        for l in [x + dx, x + 300 - dx] {
                            self.rect([l, area[1], 1, area[3]], 0, a);
                        }
                    }
                }
                self.iv_text(
                    [x + 14, 596 - lift, 273, 30],
                    if on { 0x98ff00 } else { 0 },
                    label,
                    0.5,
                );
                self.hits.push((area, Intent::Title(i)));
            }
        }
        self.art
            .sprite(&mut self.canvas, "common", 0, 0, [0, 654, 1280, 66], 1.);
        self.iv_text([40, 671, 1200, 30], 0, help, 0.5);
        self.actions_at(&[Action(Pad::A, "OK"), Action(Pad::B, "Back")], 1230, 8);
    }
}
