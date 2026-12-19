//! Live guest regions in 400×240 source pixels, placed on the same logical
//! canvas for SDL, shared Vulkan presentation and offline captures.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Region {
    pub source: Box2,
    pub dest: Box2,
}

pub(crate) fn sheet(view: &View) -> bool {
    match view {
        View::Status(_) | View::Skills(_) | View::Book(_) => true,
        View::Mido(v) => {
            matches!(
                v.tag,
                "fusion_pairs" | "fusion_notice" | "fusion_inherit" | "fusion_confirm"
            ) || v.tag == "fusion_sort" && !v.pairs.is_empty()
        }
        _ => false,
    }
}

impl Ui {
    pub(crate) fn regions(&self) -> Vec<Region> {
        let [w, h] = self.viewport;
        let (top, left) = ((720 - h) / 2, (1280 - w) / 2);
        let mut out = Vec::new();
        let mut add = |source, dest| out.push(Region { source, dest });
        let talking = matches!(
            self.previous.tag().0,
            "book_prompt" | "book_confirm" | "book_notice" | "fusion_notice"
        );
        let mut dialogue_edge = None;
        match &self.previous {
            View::Apps(v) if matches!(v.mode, 4 | 7) => {
                add([0, 163, 400, 77], [0, 474, 1280, 246]);
            }
            View::Files { .. } => {
                // Retain the complete preview above two selectable files.
                // Extend only the outermost background column in the margins.
                let height = 598 - top;
                let width = (height * 400 + 112) / 224;
                let x = (1280 - width) / 2;
                add([399, 0, 1, 224], [left, top, x - left, height]);
                add([0, 0, 400, 224], [x, top, width, height]);
                add(
                    [399, 0, 1, 224],
                    [x + width, top, 1280 - left - (x + width), height],
                );
            }
            _ if sheet(&self.previous) => {
                // Keep the portrait at native height including the original
                // overlapping wings and header. Reflow vitals beside attributes.
                // Keep the overlap at the name band, then start just
                // beyond the native MP readout to avoid duplicating digits.
                let right = 1280 - left;
                let width = (209 * h + 120) / 240;
                let seam = right - width;
                add([191, 0, 209, 240], [seam, top, width, h]);
                if talking {
                    dialogue_edge = Some((191, seam));
                }
                let wing = (17 * h + 120) / 240;
                add(
                    [174, 0, 17, 36],
                    [seam - wing, top, wing, (36 * h + 120) / 240],
                );
                add([0, 11, 174, 23], [0, 0, 520, 69]);
                add([0, 35, 190, 80], [0, 76, 266, 112]);
                let rows = if talking { 48 } else { 104 };
                add([0, 115, 180, rows], [268, 70, 252, (rows * 7 + 2) / 5]);
            }
            View::Shop(v) if v.equipment || v.fitting => {
                // During fitting, the ledger is on the left of the native
                // sheet and each stat has a second, prospective value.
                let speech = self.shop_speech_tail != 0;
                let width = (180 * h + 120) / 240;
                let seam = 1280 - left - width;
                add([220, 0, 180, 240], [seam, top, width, h]);
                if speech {
                    dialogue_edge = Some((220, seam));
                }
                if v.fitting {
                    add([0, 0, 140, 36], [0, 0, 280, 72]);
                } else {
                    add([0, 10, 177, 24], [0, 0, 522, 71]);
                }
                add([0, 36, 190, 79], [0, 74, 302, 126]);
                let rows = if speech { 48 } else { 104 };
                add(
                    [0, 115, 219, rows],
                    [306, 74, 260, (rows * 260 + 109) / 219],
                );
            }
            _ => (),
        }
        // Keep the portrait column intact. Extend the live dialogue from
        // its exact left edge, so the lower body keeps the same scale and
        // horizontal position through the entire transaction.
        if let Some((split, seam)) = dialogue_edge {
            let span = (seam - left).min((split * h + 120) / 240);
            let x = seam - span;
            let tab = (span * 44 + split / 2) / split;
            let y = (163 * h + 120) / 240;
            let body = (181 * h + 120) / 240;
            add(
                [44, 163, split - 44, 18],
                [x + tab, top + y, span - tab, body - y],
            );
            add([0, 181, split, 59], [x, top + body, span, h - body]);
        }
        out
    }
    pub(super) fn files(
        &mut self,
        slots: &[Option<crate::pages::Slot>],
        row: usize,
        saving: bool,
        empty: &str,
    ) {
        let label = if saving { "Save" } else { "Load" };
        for (i, slot) in slots.iter().enumerate() {
            let x = 15 + 633 * i as i32;
            let on = i == row;
            let y = 615 - (9. * self.motion.lift(i)).round() as i32;
            let area = [x, y, 617, 100];
            let fg = if on { PAPER } else { INK };
            self.rect([x - 3, y - 3, 623, 106], if on { LIME } else { INK }, 255);
            self.rect(area, if on { 0x08090a } else { 0xf1f0f2 }, 255);
            self.art
                .sprite(&mut self.canvas, "partypanel", 2, 0, area, 0.12);
            self.rect([x, y, 111, 38], if on { LIME } else { 0xffab00 }, 255);
            self.text([x, y, 111, 38], INK, 26., &format!("{label} 0{}", i + 1));
            if let Some(s) = slot {
                self.align([x + 118, y, 191, 38], fg, 30., &s.name, 0.);
                self.text([x + 298, y, 97, 38], fg, 24., &format!("Lv. {}", s.level));
                let t = s.seconds;
                self.align(
                    [x + 395, y, 209, 38],
                    fg,
                    28.,
                    &format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60),
                    1.,
                );
                self.align(
                    [x + 6, y + 41, 321, 52],
                    if on { LIME } else { INK },
                    27.,
                    &s.place,
                    0.,
                );
                for (j, &id) in s.party.iter().enumerate() {
                    let cell = [x + 330 + 70 * j as i32, y + 49, 66, 33];
                    self.rect(cell, INK, 180);
                    if j == 0 || id != 0 {
                        self.art.eye(&mut self.canvas, id, cell, 1.);
                    }
                }
            } else {
                self.text([x + 113, y, 481, 100], fg, 30., empty);
            }
            self.hits.push((area, Intent::Files(i)));
        }
        self.actions_at(&[Action(Pad::B, "Back"), Action(Pad::A, "OK")], 1230, 8);
    }
}
