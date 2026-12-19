use super::*;
use crate::{quest::Challenges, town::Town};

impl Ui {
    // The live quest sheet fills the guest top screen. Fit the entire image
    // beside the list at the same scale in the capture and both SDL paths.
    pub fn detail_rect(&self) -> Option<[f32; 4]> {
        matches!(
            self.previous,
            View::Status(_)
                | View::Challenges(_)
                | View::Book(_)
                | View::Skills(_)
                | View::Mido(_)
                | View::Shop(_)
        )
        .then_some([20., 110., 720., 432.])
    }
    pub(super) fn travel_help(&mut self, [x, y, w, h]: Box2, lines: &[String; 2]) {
        self.plate([x, y, w, h], false);
        for (i, line) in lines.iter().enumerate() {
            let top = if lines[1].is_empty() {
                y + h / 4
            } else {
                y + i as i32 * h / 2
            };
            self.align([x + 12, top, w - 24, h / 2], PAPER, 30., line, 0.);
        }
    }
    pub(super) fn destination(
        &mut self,
        [x, y, w, h]: Box2,
        label: &str,
        i: usize,
        active: bool,
        enabled: bool,
    ) {
        let shift = if enabled {
            (self.motion.lift(i) * 16.).round() as i32
        } else {
            0
        };
        let b = [x - shift, y, w + shift, h];
        self.rect(b, if active { 0x040608 } else { 0xe6e5e8 }, 248);
        if active {
            self.rect([x - shift, y, 4, h], LIME, 255);
            for k in 0..10 {
                self.rect(
                    [x + 12 - shift + k, y + h / 2 - 10 + k, 1, 21 - 2 * k],
                    LIME,
                    255,
                );
            }
        } else {
            self.art
                .sprite(&mut self.canvas, "partypanel", 2, 0, b, 0.16);
            self.rect([x, y + h - 1, w, 1], 0x68686a, 220);
        }
        self.align(
            [x + 27, y, w - 31, h],
            if active { LIME } else { INK },
            (h - 3).min(34) as f32,
            label,
            0.,
        );
        if enabled {
            self.hits.push((b, Intent::Move(i)))
        }
    }
    pub(super) fn town(&mut self, v: &Town) {
        let step = (456 / v.rows.len() as i32).min(57);
        self.actions_at(&v.keys, 1252, 38);
        let h = step * v.rows.len() as i32;
        self.rect([808, 112, 448, h + 12], INK, 243);
        for (i, name) in v.rows.iter().enumerate() {
            self.destination(
                [814, 118 + step * i as i32, 436, step],
                name,
                i,
                i == v.row,
                true,
            );
        }
        if let Some(id) = v.image {
            if self.previews.get(&id).is_some_and(Option::is_some) {
                self.rect([31, 252, 416, 256], INK, 235);
                self.rect([36, 257, 406, 246], PAPER, 255);
                if let Some(Some(image)) = self.previews.get(&id) {
                    crate::iv_art::blit(&mut self.canvas, image, [39, 260, 400, 240], 1.);
                }
            }
        }
        self.travel_help([32, 518, 690, 88], &v.help);
    }
    pub(super) fn detail_window(&mut self) {
        self.plate([16, 106, 728, 440], false);
        // Transparent window onto the live detail sheet.
        for row in self
            .canvas
            .data_mut()
            .chunks_exact_mut(1280 * 4)
            .take(542)
            .skip(110)
        {
            row[20 * 4..740 * 4].fill(0);
        }
    }
    pub(super) fn challenges(&mut self, v: &Challenges) {
        self.canvas
            .data_mut()
            .copy_from_slice(self.panel.backdrop.data());
        self.detail_window();
        self.rect([20, 56, 1238, 42], 0x090a0b, 242);
        self.rect([20, 96, 1238, 2], 0xffa800, 255);
        self.align([36, 54, 635, 42], GOLD, 33., "Challenge Quest", 0.);
        self.rect([766, 110, 492, 34], 0xffa800, 255);
        self.text([766, 110, 393, 34], INK, 27., "Quest");
        self.text([1159, 110, 99, 34], INK, 27., "Status");
        for (i, r) in v.rows.iter().enumerate() {
            let y = 146 + 40 * i as i32;
            let selected = i == v.row;
            self.destination([766, y, 492, 40], "", i, selected, v.sort.is_none());
            if r.new {
                self.rect([788, y + 8, 52, 24], 0xb40b08, 255);
                self.text([785, y + 7, 58, 26], 0xffef4a, 23., "NEW");
            }
            let left = if r.new { 842 } else { 793 };
            let right = if r.taken || v.delivery { 1159 } else { 1256 };
            self.align(
                [left, y, right - left, 40],
                if selected { LIME } else { INK },
                28.,
                &r.name,
                0.,
            );
            if v.delivery {
                self.rect([1159, y + 5, 96, 30], 0x67288c, 255);
                self.text([1159, y + 5, 96, 30], PAPER, 23., "Delivery");
            } else if r.taken {
                self.rect([1160, y + 6, 92, 28], 0x80ed84, 255);
                self.text([1160, y + 6, 92, 28], INK, 24., "Taken");
            }
        }
        if let Some(row) = v.sort {
            self.rect([753, 107, 515, 442], 0x030507, 161);
            self.plate([851, 164, 320, 291], false);
            self.text([851, 164, 320, 40], GOLD, 29., "Sort");
            for (i, label) in ["Time", "Type", "Difficulty", "Incomplete", "Repeatable"]
                .iter()
                .enumerate()
            {
                self.destination(
                    [859, 206 + i as i32 * 48, 304, 48],
                    label,
                    i,
                    i == row,
                    true,
                )
            }
        }
        self.travel_help([20, 564, 1238, 76], &v.help);
        self.actions_at(&v.keys, 1258, 654);
    }
}
