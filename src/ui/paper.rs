//! IV profile sheets share the original stippled parchment and scroll arrows.
use super::*;

impl Ui {
    pub(super) fn silver_paper(&mut self, [x, y, w, h]: Box2) {
        self.rect([x, y, w, h], 0x818181, 255);
        self.art
            .sprite(&mut self.canvas, "commonbg", 0, 0, [x, y, w, h], 1.);
        self.rect([x + 6, y + 5, w - 12, h - 10], 0xffffff, 192);
    }

    pub(super) fn scroll_track(
        &mut self,
        [x, y, w, h]: Box2,
        first: usize,
        visible: usize,
        total: usize,
    ) {
        if w < 10 || h < 60 || visible == 0 || total == 0 {
            return;
        }
        let marker = 14;
        let free = h - 2 * (marker + 7);
        let count = total.max(visible);
        let height = ((free as usize * visible / count) as i32).clamp(5, free);
        let last = count - visible;
        let shift = ((free - height) as usize * first.min(last) / last.max(1)) as i32;
        let mid = x + w / 2;
        for (top, down, can) in [(y, false, first > 0), (y + h - marker, true, first < last)] {
            let index = if can { 160 } else { 158 } + u16::from(down);
            self.art.sprite(
                &mut self.canvas,
                "status",
                1,
                index,
                [mid - 10, top, 20, marker],
                1.,
            );
        }
        let top = y + marker + 7;
        self.rect([mid - 4, top, 8, free], 0, 255);
        self.rect([mid - 2, top + 2 + shift, 4, height - 4], 0xffffff, 255);
    }
    pub(super) fn tab_arrows(&mut self, keys: &[Action]) {
        for (side, left, caption, arrow) in [(Pad::L, 0, 234, 238), (Pad::R, 420, 235, 239)] {
            if !keys.iter().any(|a| a.0 == side) {
                continue;
            }
            let (a, b) = if side == Pad::L {
                (left + 6, left + 45)
            } else {
                (left + 59, left - 22)
            };
            self.art
                .sprite(&mut self.canvas, "status", 1, arrow, [a, 222, 36, 18], 1.);
            if self.hints.held {
                self.art
                    .sprite(&mut self.canvas, "status", 1, caption, [b, 222, 80, 18], 1.);
            }
            self.hits.push((
                if self.hints.held {
                    [if side == Pad::L { 0 } else { 397 }, 216, 123, 32]
                } else {
                    [a - 4, 216, 44, 32]
                },
                Intent::Key(side),
            ));
        }
    }
    pub(super) fn profile_sheet(
        &mut self,
        lines: &[String],
        total: usize,
        first: usize,
        alignment: &str,
        keys: &[Action],
    ) {
        self.page(glass::SHEET);
        self.rect([0, 216, 520, 31], 0, 255);
        let mut stamp = |id, x, y, w, h| {
            self.art
                .sprite(&mut self.canvas, "status", 1, id, [x, y, w, h], 1.)
        };
        if !stamp(154, 134, 221, 96, 22) {
            self.iv_text([126, 217, 116, 30], 0xffae00, "[Profile]", 0.5)
        }
        let sprite = match alignment {
            "NEUTRAL" => 155,
            "CHAOS" => 156,
            "LAW" => 157,
            _ => 0,
        };
        if sprite != 0
            && !self.art.sprite(
                &mut self.canvas,
                "status",
                1,
                sprite,
                [292, 228, 92, 18],
                1.,
            )
        {
            self.iv_name([290, 222, 96, 22], 0xffffff, alignment, 1.);
        }
        self.tab_arrows(keys);
        self.glass([6, 250, 508, 388]);
        self.rect([6, 638, 508, 3], 0x262626, 235);
        if total > 0 {
            self.scroll_track([481, 259, 28, 367], first, 8, total);
        }
        for (row, line) in lines.iter().take(8).enumerate() {
            self.iv_text([17, 273 + 45 * row as i32, 458, 30], 0, line, 0.);
        }
        if total > 8 {
            for (y, key) in [(248, Pad::UP), (443, Pad::DOWN)] {
                self.hits.push(([0, y, 520, 195], Intent::Key(key)));
            }
        }
    }
}
