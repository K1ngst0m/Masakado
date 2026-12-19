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
        if matches!(
            v.tag,
            "fusion_conditions" | "fusion_filter" | "fusion_result"
        ) {
            self.align(
                [729, 50, 348, 38],
                GOLD,
                27.,
                &format!("Fusion Possible    Lv. {}", v.limit),
                1.,
            );
        }
        let total = v.total.max(rows);
        if (total > 8 || v.tag == "fusion_result") && v.tag != "fusion_inherit" {
            self.align(
                [1090, 50, 158, 38],
                PAPER,
                27.,
                &format!("{} / {}", v.start + focus + 1, total),
                1.,
            );
        }
        if v.horizontal && v.tag != "fusion_result" {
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
        } else if matches!(v.tag, "fusion_pairs" | "fusion_notice") {
            if let Some(d) = v.results.first() {
                self.demon_line(775, 106, d, true);
                self.align([1005, 108, 246, 50], GOLD, 24., &v.rows[focus], 1.);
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
            for (i, d) in v.results.iter().enumerate() {
                let on = i == focus;
                let color = if d.level > v.limit { 0xff8073 } else { GOLD };
                let name = if on { LIME } else { PAPER };
                if v.horizontal {
                    let step = (492 / rows as i32).min(430);
                    let x = 1012 - rows as i32 * step / 2 + step * i as i32;
                    let y = 143 - (self.motion.lift(i) * 16.).round() as i32;
                    let width = step - 6;
                    self.mido_button([x, y, width, 389], v.start + i, on, true);
                    self.text([x, y + 3, width, 43], name, 31., &d.name);
                    let w = (width - 6).min(160);
                    self.art.fusion_portrait(
                        &mut self.canvas,
                        d.id,
                        [x + (width - w) / 2, y + 48, w, 258],
                        if d.level > v.limit { 0.66 } else { 1. },
                    );
                    if v.unregistered[i] {
                        self.rect([x + 4, y + 273, 72, 30], 0xab190b, 240);
                        self.text([x + 4, y + 273, 72, 30], PAPER, 24., "NEW");
                    }
                    self.text(
                        [x, y + 307, width, 35],
                        color,
                        28.,
                        &format!("Lv.{}", d.level),
                    );
                    self.text([x, y + 342, width, 38], PAPER, 27., &d.race);
                } else {
                    let y = 116 + i as i32 * 53;
                    let x = 780 - (self.motion.lift(i) * 14.).round() as i32;
                    self.mido_button([x, y, 1255 - x, 48], v.start + i, on, false);
                    self.art
                        .eye(&mut self.canvas, d.id, [x + 7, y + 8, 64, 32], 1.);
                    self.text([x + 74, y, 76, 48], color, 25., &format!("Lv.{}", d.level));
                    self.align([x + 150, y, 113, 48], GOLD, 25., &d.race, 0.);
                    self.align([x + 263, y, 144, 48], name, 29., &d.name, 0.);
                    if v.unregistered[i] {
                        self.rect([1186, y + 9, 63, 30], 0xab190b, 240);
                        self.text([1186, y + 9, 63, 30], PAPER, 22., "NEW");
                    }
                }
            }
        } else if let Some((labels, parent)) = &v.parent {
            for (i, label) in labels.iter().enumerate() {
                let y = 116 + i as i32 * 53;
                self.plate([766, y, 242, 48], false);
                self.align(
                    [771, y, 234, 48],
                    if i == *parent { LIME } else { PAPER },
                    26.,
                    label,
                    0.,
                );
            }
            for (i, label) in v.rows.iter().enumerate() {
                let y = 116 + i as i32 * 53;
                let on = i == focus;
                self.mido_button([1013, y, 242, 48], v.start + i, on, false);
                self.align(
                    [1018, y, 232, 48],
                    if on { LIME } else { PAPER },
                    29.,
                    label,
                    0.,
                );
            }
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
                self.mido_button([x, y, 1255 - x, 48], v.start + i, on, false);
                let mut right = 1250;
                if let Some(value) = v.values.get(i) {
                    right = 1040;
                    self.align(
                        [right, y, 204, 48],
                        if value == "Don't specify" || value == "Off" {
                            0xadb3ba
                        } else {
                            GOLD
                        },
                        28.,
                        value,
                        1.,
                    );
                }
                self.align(
                    [x + 12, y, right - 12 - x, 48],
                    if on { LIME } else { PAPER },
                    31.,
                    label,
                    0.,
                )
            }
        }
        self.travel_help([20, 563, 1238, 76], &v.help);
        if v.tag == "fusion_notice" {
            self.hits.truncate(first_hit);
        }
        self.actions_at(&v.keys, 1258, 654);
        // Keep the sheet throughout the skill transfer and page handoff.
        // The outgoing cells cannot own clicks on the incoming page.
        if matches!(v.phase, 16 | 33) {
            self.hits.truncate(first_hit);
        }
    }
}
