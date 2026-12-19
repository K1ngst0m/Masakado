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

pub(crate) fn sheet_dialogue(view: &View) -> bool {
    matches!(
        view.tag().0,
        "delete_prompt"
            | "delete_confirm"
            | "book_prompt"
            | "book_confirm"
            | "book_notice"
            | "fusion_notice"
    )
}

// The level sheet slides out during the first two skill phases.
// Keep the same crop until the guest switches to its central portrait.
pub(super) fn growth_sheet(view: &View) -> bool {
    matches!(view, View::Lesson(v) if v.stage==11 || (v.stage==13 && v.phase<=1))
}

impl Ui {
    pub(super) fn lesson_band(&self) -> Box2 {
        let h = self.viewport[1];
        let y = (720 - h) / 2 + (34 * h + 120) / 240;
        let end = (720 - h) / 2 + (115 * h + 120) / 240;
        [0, y, self.growth_width(), end - y]
    }
    pub(super) fn growth_width(&self) -> i32 {
        1280 - (184 * self.viewport[1] + 120) / 240
    }

    pub(crate) fn regions(&self) -> Vec<Region> {
        let [w, h] = self.viewport;
        let (top, left) = ((720 - h) / 2, (1280 - w) / 2);
        let mut out = Vec::new();
        let mut add = |source, dest| out.push(Region { source, dest });
        let talking = sheet_dialogue(&self.previous);
        let mut dialogue_edge = None;
        match &self.previous {
            view if growth_sheet(view) => {
                // An unlabelled system caption can slide over the bottom two
                // stats in the middle of this phase. Preserve it in one piece.
                let [_, y, w, dh] = self.lesson_band();
                add([216, 0, 184, 240], [w, top, 1280 - w, h]);
                add([0, 0, 216, 34], [0, top, w, y - top]);
                add([0, 115, 216, 125], [0, y + dh, w, top + h - y - dh]);
                add([0, 34, 190, 81], [0, y, 254, 108]);
            }
            View::Level(_) => {
                // The level sheet extends 25 pixels beyond the usual stat
                // bars. Retain the +N cells and the full-height portrait.
                let seam = self.growth_width();
                let width = 1280 - seam;
                let y = top + (34 * h + 120) / 240;
                add([216, 0, 184, 240], [seam, top, width, h]);
                add([0, 0, 216, 34], [0, top, seam, y - top]);
                let height = 216 - y;
                let side = seam * 42 / 100;
                add([0, 34, 190, 81], [0, y, side, height]);
                add([0, 115, 216, 83], [side + 2, y, side, height]);
                let x = side * 2 + 4;
                add([6, 198, 105, 20], [x, y + height / 2 - 30, seam - x, 22]);
                add([18, 218, 173, 22], [x, y + height / 2 + 4, seam - x, 16]);
            }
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
                // Both halves share the 1280-wide interaction canvas. On
                // ultrawide displays keep the extra margin outside the pair.
                let right = 1280;
                let width = (209 * h + 120) / 240;
                let seam = right - width;
                add([191, 0, 209, 240], [seam, top, width, h]);
                if talking {
                    dialogue_edge = Some((191, seam));
                }
                // Match the same scanlines on either side of the seam.
                // The top of a demon's wing can extend well into the name.
                let band_end = top + (34 * h + 120) / 240;
                add([0, 0, 191, 34], [0, top, seam, band_end - top]);
                let data_y = band_end.max(76);
                add([0, 35, 190, 80], [0, data_y, 266, 112]);
                let rows = if talking { 48 } else { 81 };
                add([0, 115, 180, rows], [268, data_y, 252, (rows * 7 + 2) / 5]);
            }
            View::Shop(v) if v.equipment || v.fitting => {
                // During fitting, the ledger is on the left of the native
                // sheet and each stat has a second, prospective value.
                let speech = self.shop_speech_tail != 0;
                let width = (180 * h + 120) / 240;
                let seam = 1280 - width;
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
        // One heading for the operation, with the two records aligned below
        // the portrait. Keep the offset common to art and click rectangles.
        self.rect([0, 598, 1280, 122], 0x101010, 255);
        for (i, slot) in slots.iter().enumerate() {
            let x = 15 + 633 * i as i32;
            let y = 615 - (9. * self.motion.lift(i)).round() as i32;
            let on = row == i;
            let area = [x, y, 617, 100];
            self.rect(area, 0xf3efc7, 255);
            self.rect([x, y, 617, 31], 0, 255);
            self.iv_name(
                [x + 8, y + 4, 105, 22],
                0xffae00,
                if !on {
                    "No."
                } else if saving {
                    "Save"
                } else {
                    "Load"
                },
                0.,
            );
            self.iv_number(
                [x + 70, y + 3, 39, 24],
                0xffffff,
                &format!("{:02}", i + 1),
                0.,
            );
            if let Some(s) = slot {
                self.iv_text([x + 130, y, 300, 30], 0xffffff, &s.name, 0.);
                self.iv_name([x + 511, y + 5, 36, 22], 0xffae00, "Lv", 0.);
                self.iv_number(
                    [x + 546, y + 3, 58, 24],
                    0xffffff,
                    &format!("{:02}", s.level),
                    1.,
                );
                self.rect([x, y + 31, 617, 32], 0x683b00, 255);
                self.rect([x, y + 32, 79, 30], 0xffa700, 255);
                self.art.sprite(
                    &mut self.canvas,
                    "saveload",
                    0,
                    33,
                    [x + 78, y + 32, 24, 30],
                    1.,
                );
                self.art.sprite(
                    &mut self.canvas,
                    "saveload",
                    0,
                    41,
                    [x + 8, y + 33, 68, 28],
                    1.,
                );
                self.iv_name([x + 106, y + 36, 500, 22], 0xffb522, &s.place, 1.);
                self.rect([x, y + 64, 313, 35], 0xffffff, 255);
                self.rect([x, y + 64, 127, 35], 0xaeadad, 255);
                self.art.sprite(
                    &mut self.canvas,
                    "saveload",
                    0,
                    40,
                    [x + 126, y + 64, 27, 35],
                    1.,
                );
                self.art.sprite(
                    &mut self.canvas,
                    "saveload",
                    0,
                    34,
                    [x + 1, y + 66, 124, 30],
                    1.,
                );
                let t = s.seconds;
                self.iv_number(
                    [x + 154, y + 69, 149, 24],
                    0x272627,
                    &format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60),
                    1.,
                );
                for (j, &id) in s.party.iter().enumerate() {
                    let cell = [x + 329 + j as i32 * 71, y + 65, 66, 33];
                    if j == 0 || id != 0 {
                        self.art.eye(&mut self.canvas, id, cell, 1.);
                    } else {
                        self.art
                            .sprite(&mut self.canvas, "saveload", 0, 18, cell, 1.);
                    }
                }
            } else {
                self.iv_text([x + 18, y + 46, 581, 30], 0, empty, 0.5);
            }
            if on {
                for r in [
                    [x - 3, y - 3, 623, 3],
                    [x - 3, y + 100, 623, 3],
                    [x - 3, y, 3, 100],
                    [x + 617, y, 3, 100],
                ] {
                    self.rect(r, 0xc0ff60, 255);
                }
            } else {
                self.rect(area, 0x606060, 132);
            }
            self.hits.push((area, Intent::Files(i)));
        }
        self.actions_at(&[Action(Pad::B, "Back"), Action(Pad::A, "OK")], 1230, 8);
    }
}
