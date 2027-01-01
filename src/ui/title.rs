//! Title and Sound lie under the original logo.
use super::*;

/// As light as the picture behind the help.
pub(super) const BAND: u32 = 0xe4e4e4;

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
            // As light as the help below, from one side to the other.
            self.rect([0, 566, 1280, 88], BAND, 255);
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
        if self.panel.full.is_some() {
            // Its lower edge would cross the band, which goes on below.
            self.rect([0, 714, 1280, 6], BAND, 255);
        }
        self.iv_text([40, 671, 1200, 30], 0, help, 0.5);
        self.actions_at(&[Action(Pad::A, "OK"), Action(Pad::B, "Back")], 1230, 8);
    }
}

#[test]
fn the_title_rows_lie_on_one_plain_band() {
    let mut ui = Ui::new(None, 5. / 3.).unwrap();
    let view = View::Title {
        row: 1,
        rows: ["New Game", "Load Game", "Audio Settings", "Add-On Content"]
            .map(String::from)
            .into(),
        help: String::new(),
        audio: false,
        levels: None,
    };
    ui.update(&view, 1, None);
    for (x, y) in [(0, 566), (1279, 566), (0, 653), (1279, 653), (640, 568)] {
        let p = ui.canvas.pixel(x, y).unwrap();
        assert_eq!(
            [p.red(), p.green(), p.blue(), p.alpha()],
            [228, 228, 228, 255]
        );
    }
    for (aspect, zoom) in [(5. / 3., 1.), (5. / 3., 1.875), (1.6, 1.5), (16. / 9., 1.)] {
        let mut ui = Ui::new(None, aspect).unwrap();
        ui.density(zoom);
        ui.update(&view, 1, None);
        let shown = ui.layer();
        let (w, h) = (shown.width(), shown.height());
        let (_, full) = extent(aspect);
        assert!(h.abs_diff((full as f32 * zoom) as u32) <= 2, "{aspect}");
        if h == ui.canvas.height() {
            continue;
        }
        for y in (h + ui.canvas.height()) / 2..h {
            for x in [0, w / 2, w - 1] {
                assert_eq!(shown.pixel(x, y).unwrap().red(), 228, "{aspect} {x} {y}");
            }
        }
        // The scene shows above the rows.
        assert_eq!(shown.pixel(w / 2, 9).unwrap().alpha(), 0);
    }
}
