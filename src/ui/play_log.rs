use super::*;
use crate::play_log::PlayLog;

impl Ui {
    pub(super) fn play_log(&mut self, v: &PlayLog) {
        self.canvas
            .data_mut()
            .copy_from_slice(self.panel.backdrop.data());
        self.rect([42, 12, 1196, 48], 0, 255);
        self.iv_name([77, 19, 540, 34], 0xffaf00, "Play Log", 0.);
        if let Some(p) = &v.candle {
            self.candle_strip(p, 906, 21);
        }
        for (i, (label, value)) in v.lines.iter().enumerate() {
            let y = 79 + i as i32 * 117;
            self.rect([105, y + 4, 1050, 103], 0x050305, 166);
            self.silver_paper([104, y, 1050, 102]);
            self.rect([104, y, 1050, 51], 0, 255);
            self.iv_text([137, y + 9, 982, 33], 0xffaf00, label, 0.);
            self.iv_text([137, y + 59, 982, 32], 0, value, 1.);
        }
        self.scroll_track([1177, 77, 40, 570], v.first, 5, v.count);
        if !v.keys.is_empty() {
            if v.first > 0 {
                self.hits.push(([1158, 65, 80, 286], Intent::Key(Pad::UP)))
            }
            if v.first + 5 < v.count {
                self.hits
                    .push(([1158, 351, 80, 305], Intent::Key(Pad::DOWN)))
            }
        }
        self.actions_at(&v.keys, 1238, 674);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arrows_follow_the_same_bounds_as_the_five_rows() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut v = PlayLog {
            candle: None,
            first: 0,
            count: 12,
            lines: vec![("Time".into(), "0H 5M".into()); 5],
            keys: vec![Action(Pad::B, "Back")],
        };
        for (i, up, down) in [(0, false, true), (1, true, true), (7, true, false)] {
            v.first = i;
            ui.update(&View::PlayLog(v.clone()), i as u64 + 1, None);
            assert_eq!(
                ui.hit((1197. / 1280., 84. / 720.), false),
                up.then_some(Intent::Key(Pad::UP))
            );
            assert_eq!(
                ui.hit((1197. / 1280., 640. / 720.), false),
                down.then_some(Intent::Key(Pad::DOWN))
            );
        }
        v.keys.clear();
        ui.update(&View::PlayLog(v), 10, None);
        assert_eq!(ui.hit((1197. / 1280., 84. / 720.), false), None);
    }
}
