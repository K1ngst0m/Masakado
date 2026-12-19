use super::*;
use crate::mido::{Demon, Page};

impl Ui {
    fn demon_line(&mut self, x: i32, y: i32, d: &Demon, active: bool) {
        self.art
            .eye(&mut self.canvas, d.id, [x + 5, y + 13, 64, 32], 1.);
        self.align(
            [x + 73, y + 1, 155, 31],
            if active { LIME } else { PAPER },
            28.,
            &d.name,
            0.,
        );
        self.align(
            [x + 73, y + 30, 155, 25],
            GOLD,
            22.,
            &format!("Lv.{}  {}", d.level, d.race),
            0.,
        );
    }
    fn mido_button(&mut self, b: Box2, index: usize, active: bool, horizontal: bool) {
        self.plate(b, active);
        self.hits.push((
            b,
            if horizontal {
                Intent::Camp(index)
            } else {
                Intent::Move(index)
            },
        ))
    }
    pub(super) fn mido(&mut self, v: &Page) {
        self.canvas
            .data_mut()
            .copy_from_slice(self.panel.backdrop.data());
        self.detail_window();
        self.rect([20, 48, 1238, 45], 0x090b0e, 235);
        self.rect([20, 92, 1238, 3], 0xffa800, 255);
        self.align([35, 48, 690, 44], GOLD, 35., &v.heading, 0.);
        let first_hit = self.hits.len();
        let rows = v.rows.len();
        let focus = v.row;
        let first = focus.saturating_sub(6).min(rows.saturating_sub(8));
        if rows > 8 && v.tag != "fusion_inherit" {
            self.align(
                [1090, 50, 158, 38],
                PAPER,
                27.,
                &format!("{} / {}", focus + 1, rows),
                1.,
            );
        }
        if v.horizontal {
            self.text([769, 110, 486, 43], GOLD, 29., "Recommended");
            for (i, (pair, result)) in v.pairs.iter().zip(&v.results).take(3).enumerate() {
                let y = 158 + i as i32 * 72;
                self.plate([769, y, 486, 65], false);
                for (k, d) in pair.iter().enumerate() {
                    self.art.eye(
                        &mut self.canvas,
                        d.id,
                        [781 + k as i32 * 102, y + 12, 80, 40],
                        1.,
                    );
                }
                self.text([860, y, 25, 63], GOLD, 27., "+");
                self.text([963, y, 30, 63], GOLD, 27., "=");
                self.demon_line(1004, y + 3, result, false);
            }
            for (i, label) in v.rows.iter().enumerate() {
                let x = 1012 - 61 * rows as i32 + 122 * i as i32;
                let y = 426 - (15. * self.motion.lift(i)).round() as i32;
                let on = focus == i;
                self.mido_button([x, y, 115, 108], i, on, true);
                self.art.command(
                    &mut self.canvas,
                    label,
                    false,
                    [x + 30, y + 8, 55, 55],
                    false,
                );
                self.text(
                    [x, y + 68, 115, 35],
                    if on { LIME } else { PAPER },
                    29.,
                    label,
                );
            }
        } else if v.tag == "fusion_pairs" {
            if let Some(d) = v.results.first() {
                self.demon_line(775, 106, d, true)
            }
            let from = focus.saturating_sub(4).min(rows.saturating_sub(6));
            for (i, pair) in v.pairs.iter().enumerate().skip(from).take(6) {
                let y = 169 + (i - from) as i32 * 63;
                let on = i == focus;
                self.mido_button([766, y, 491, 58], i, on, false);
                self.demon_line(774, y, &pair[0], on);
                self.text([997, y, 27, 56], GOLD, 26., "+");
                self.demon_line(1026, y, &pair[1], on);
            }
        } else if v.tag == "fusion_result" {
            let d = &v.results[0];
            self.mido_button([797, 125, 424, 385], 0, true, false);
            self.art
                .portrait(&mut self.canvas, d.id, [898, 136, 211, 336], 1.);
            self.text(
                [804, 460, 408, 44],
                PAPER,
                34.,
                &format!("Lv.{}  {}   {}", d.level, d.race, d.name),
            );
        } else if matches!(v.tag, "fusion_inherit" | "fusion_confirm") {
            let choices = if v.tag == "fusion_confirm" {
                &v.staged
            } else {
                &v.candidates
            };
            let active = if v.tag == "fusion_confirm" {
                "Skills"
            } else {
                "Parent Skills"
            };
            self.text([765, 102, 490, 42], GOLD, 30., active);
            for (i, e) in choices.iter().enumerate().skip(first).take(8) {
                let y = 147 + (i - first) as i32 * 48;
                let on = focus == i;
                let x = 779 - (self.motion.lift(i) * 13.).round() as i32;
                let b = [x, y, 1255 - x, 43];
                self.move_row(e, b, on);
                if v.staged.contains(e) && v.tag == "fusion_inherit" {
                    self.rect([x + 4, y + 2, 4, 39], LIME, 255);
                }
                self.hits.push((b, Intent::Move(i)));
            }
            if v.tag == "fusion_inherit" {
                let names = v
                    .staged
                    .iter()
                    .map(|e| e.name.as_str())
                    .collect::<Vec<_>>()
                    .join("   /   ");
                self.align([731, 48, 514, 44], LIME, 27., &names, 0.);
            }
        } else {
            for (i, label) in v.rows.iter().enumerate().skip(first).take(8) {
                let x = 780 - (self.motion.lift(i) * 14.).round() as i32;
                let y = 116 + (i - first) as i32 * 53;
                let on = i == focus;
                self.mido_button([x, y, 1255 - x, 48], i, on, false);
                self.align(
                    [x + 12, y, 1238 - x, 48],
                    if on { LIME } else { PAPER },
                    31.,
                    label,
                    0.,
                )
            }
        }
        self.travel_help([20, 563, 1238, 76], &v.help);
        self.actions_at(&v.keys, 1258, 654);
        // Keep the sheet throughout the skill transfer and page handoff.
        // The outgoing cells cannot own clicks on the incoming page.
        if matches!(v.phase, 16 | 33) {
            self.hits.truncate(first_hit);
        }
    }
}
