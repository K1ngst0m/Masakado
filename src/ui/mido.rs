use super::*;
use crate::mido::{Demon, Page};

impl Page {
    pub(super) fn sheet(&self) -> bool {
        matches!(
            self.tag,
            "fusion_pledge"
                | "fusion_recommended"
                | "fusion_pairs"
                | "fusion_notice"
                | "fusion_special"
                | "fusion_special_notice"
                | "fusion_inherit"
                | "fusion_skill_notice"
                | "fusion_confirm"
        ) || (self.tag == "fusion_sort" && !self.pairs.is_empty())
    }
}

impl Ui {
    pub(super) fn mido_header(&mut self, x: i32, y: i32, w: i32, title: &str, tail: &str) {
        self.rect([x, y, w, 36], 0x040507, 255);
        self.rect([x, y + 34, w, 2], 0xffa800, 255);
        let extra = if tail.is_empty() {
            0
        } else {
            (tail.chars().count() as i32 * 14 + 20).min(w / 2)
        };
        self.align([x + 5, y, w - extra - 10, 34], GOLD, 29., title, 0.);
        if extra > 0 {
            self.align([x + w - extra - 4, y, extra, 34], PAPER, 24., tail, 1.);
        }
    }
    pub(super) fn mido_row(&mut self, b: Box2, on: bool) {
        let [x, y, w, h] = b;
        self.rect(b, if on { 0x030406 } else { 0xe9e8eb }, 255);
        if on {
            self.rect([x, y, 4, h], LIME, 255);
        } else {
            self.art
                .sprite(&mut self.canvas, "partypanel", 2, 0, b, 0.15);
            self.rect([x, y + h - 1, w, 1], 0x767578, 255);
        }
    }
    pub(super) fn mido_help(&mut self, x: i32, y: i32, w: i32, lines: &[String; 2]) {
        if lines.iter().all(String::is_empty) {
            return;
        }
        let h = if lines[1].is_empty() { 32 } else { 58 };
        self.rect([x, y, w, h], 0x0b0b0d, 250);
        for (i, line) in lines.iter().enumerate() {
            self.align([x + 5, y + 29 * i as i32, w - 10, 30], PAPER, 24., line, 0.);
        }
    }
    fn recommended_result(&mut self, x: i32, y: i32, d: &Demon, new: bool) {
        self.fusion_eye(d, [x + 179, y + 10, 64, 32]);
        self.iv_text([x + 247, y + 1, 152, 26], INK, &d.name, 0.);
        self.iv_name(
            [x + 247, y + 29, if new { 96 } else { 152 }, 22],
            0x383238,
            &format!("Lv.{}  {}", d.level, d.race),
            0.,
        );
        if new {
            self.fusion_new(x + 347, y + 30, 52);
        }
    }
    fn fusion_band(&mut self, title: &str, v: &Page) {
        let height = if matches!(
            v.tag,
            "fusion_notice" | "fusion_special_notice" | "fusion_skill_notice"
        ) {
            252
        } else {
            504
        };
        self.rect([0, 216, 520, height], 0, 255);
        self.iv_name([9, 220, 214, 22], 0xffad00, title, 0.);
    }
    fn ingredient(&mut self, d: &Demon, x: i32, y: i32, on: bool) {
        self.iv_name(
            [x + 5, y + 1, 174, 23],
            if on { 0xffffff } else { 0 },
            &d.name,
            0.,
        );
        self.rect(
            [x + 2, y + 26, 56, 23],
            if on { 0x414141 } else { 0xc5c5c5 },
            255,
        );
        self.iv_name(
            [x + 4, y + 29, 23, 16],
            if on { 0xffb400 } else { 0x424242 },
            "Lv.",
            0.,
        );
        self.iv_number(
            [x + 27, y + 27, 29, 21],
            if on { 0xffffff } else { 0 },
            &d.level.to_string(),
            1.,
        );
        self.iv_name(
            [x + 60, y + 27, 67, 21],
            if on { 0xffac00 } else { 0x603500 },
            &d.race,
            0.,
        );
        self.ingredient_eye(d, [x + 129, y + 24, 52, 26]);
    }
    fn combinations(&mut self, v: &Page) {
        let notice = v.tag == "fusion_notice";
        self.fusion_band("Combination", v);
        let count = if notice { 3 } else { 6 };
        let first = v.window.min(v.row).max((v.row + 1).saturating_sub(count));
        let height = if notice { 196 } else { 340 };
        self.silver_paper([0, 271, 520, height]);
        self.rect([0, 246, 520, 25], 0xff9c00, 255);
        for (x, w, label) in [(0, 188, "1st"), (188, 188, "2nd"), (376, 144, "Cost")] {
            self.iv_text([x, 247, w, 23], 0, label, 0.5);
        }
        self.rect([188, 271, 188, height], 0, 34);
        for i in 0..count {
            self.rect([0, 275 + 55 * i as i32, 520, 25], 0, 55);
        }
        self.scroll_track([495, 280, 23, height - 14], first, count, v.pairs.len());
        for selected in [false, true] {
            for (i, pair) in v
                .pairs
                .iter()
                .enumerate()
                .skip(first)
                .take(count)
                .filter(|(i, _)| (*i == v.row) == selected)
            {
                let lift = (self.motion.lift(i) * 4.).round() as i32;
                let y = 276 + 55 * (i - first) as i32;
                let b = [6 - lift, y - lift, 483 + 2 * lift, 54 + 2 * lift];
                if selected {
                    self.rect(b, 0, 255);
                    self.rect([b[0], b[1] + b[3] - 3, b[2], 3], 0xce0000, 255);
                }
                self.ingredient(&pair[0], 8, y, selected);
                self.ingredient(&pair[1], 196, y, selected);
                if let Some(price) = v.charges[i] {
                    self.iv_number(
                        [381, y + 15, 100, 24],
                        if price > v.money {
                            0xe10008
                        } else if selected {
                            0xffffff
                        } else {
                            0
                        },
                        &price.to_string(),
                        1.,
                    );
                } else {
                    self.iv_name([381, y + 15, 100, 22], 0x5b3830, "Book", 1.);
                }
                if !notice {
                    self.hits.push((b, Intent::Move(i)));
                }
            }
        }
        if !notice {
            self.sheet_footer(&v.help, &[]);
        }
    }
    fn special_components(&mut self, v: &Page) {
        let notice = v.tag == "fusion_special_notice";
        self.fusion_band("Special", v);
        if v.results.first().is_some_and(|d| d.stock) {
            self.iv_name([105, 220, 96, 22], LIME, "In stock", 0.);
        }
        // The native heading already contains the result's level and name.
        self.iv_name(
            [204, 220, 306, 22],
            PAPER,
            &format!("Fusion Possible:  Lv. {}", v.limit),
            1.,
        );
        self.rect([0, 246, 520, 28], 0xff9c00, 255);
        self.iv_name([0, 249, 382, 22], 0, "Components", 0.5);
        self.iv_name([382, 249, 138, 22], 0, "Cost", 0.5);
        let end = if notice { 466 } else { 612 };
        self.silver_paper([0, 274, 520, end - 274]);
        let rows = v.components.len().div_ceil(2).max(1) as i32;
        let stride = if notice { 92 } else { 112 };
        let area = [0, 280, 520, rows * stride];
        self.mido_row(area, true);
        self.rect([191, 280, 191, area[3]], 0xffffff, 28);
        for (i, d) in v.components.iter().enumerate() {
            let x = 11 + 191 * (i % 2) as i32;
            let y = 280 + stride * (i / 2) as i32 + (stride - 88) / 2;
            self.ingredient_eye(d, [x, y + 5, 66, 33]);
            self.iv_name(
                [x + 72, y + 11, 93, 22],
                GOLD,
                &format!("Lv. {}", d.level),
                0.,
            );
            self.iv_name([x, y + 40, 169, 20], GOLD, &d.race, 0.);
            self.iv_text([x, y + 62, 169, 24], PAPER, &d.name, 0.);
        }
        if let Some(&Some(price)) = v.charges.first() {
            self.iv_number(
                [385, 280 + area[3] / 2 - 13, 125, 26],
                if price > v.money { 0xff382b } else { PAPER },
                &price.to_string(),
                1.,
            );
        }
        if !notice {
            self.sheet_footer(&v.help, &[]);
            if v.keys.iter().any(|k| k.0 == Pad::A && k.1 == "OK") {
                self.hits.push((area, Intent::Move(0)));
            }
        }
    }

    pub(super) fn inherit_skill(
        &mut self,
        e: &crate::battle::Entry,
        b: Box2,
        focus: bool,
        staged: bool,
    ) {
        let [x, y, w, h] = b;
        let mid = y + h / 2;
        if focus {
            self.rect(b, 0, 255);
            self.rect([x, y + h - 3, w, 3], 0xc80000, 255);
        }
        if let Some(key) = e.icon {
            self.tile(key, [x + 4, mid, 24], focus);
        }
        self.skill_rank(x + 30, mid, e.rank);
        let colour = match (staged, focus) {
            (true, true) => 0x6eff00,
            (true, false) => 0x168400,
            (false, true) => 0xffffff,
            _ => 0,
        };
        let size = if focus { 26 } else { 23 };
        self.iv_text([x + 32, mid - size / 2, w - 94, size], colour, &e.name, 0.);
        if let Some(cost) = e.detail.strip_suffix(" MP") {
            let end = x + w - 4;
            if w > 260 {
                self.sheet_cost([end, mid, 74], 2., cost, focus);
            } else {
                self.close_cost([end - 2, mid], [2., glass::PLATE], cost, focus);
            }
        }
    }
    fn inheritance(&mut self, v: &Page) {
        let confirm = v.tag == "fusion_confirm";
        let notice = v.tag == "fusion_skill_notice";
        let entries = if confirm { &v.staged } else { &v.candidates };
        let visible = if notice { 5 } else { 8 };
        let first = v.window.min(v.row).max((v.row + 1).saturating_sub(visible));
        self.fusion_band(if confirm { "Skills" } else { "Select Skill" }, v);
        self.silver_paper([0, 246, 520, if notice { 182 } else { 366 }]);
        let (right, width, top, step) = if notice {
            (260, 239, 278, 30)
        } else if confirm {
            (0, 520, 251, 35)
        } else {
            (260, 239, 281, 33)
        };
        if !confirm {
            self.rect([0, 246, 520, 30], 0xff9900, 255);
            self.iv_text([0, 248, 188, 26], 0, "Inheriting", 0.5);
            self.art
                .eye(&mut self.canvas, v.results[0].id, [190, 248, 52, 26], 1.);
            self.iv_text([263, 248, 251, 26], 0, "Parent Skills", 0.5);
            self.rect(
                [244, 246, 16, if notice { 182 } else { 298 }],
                0x494949,
                255,
            );
            for (i, height) in [5, 11, 17, 23].into_iter().enumerate() {
                self.rect(
                    [246 + i as i32 * 3, 261 - height / 2, 2, height],
                    0xc4ff42,
                    255,
                );
            }
            for i in 0..visible {
                let y = top + i as i32 * step;
                let b = [1, y, 242, step - 1];
                if i >= v.capacity {
                    self.rect(b, 0, 173);
                } else if let Some(e) = v.staged.get(i) {
                    self.inherit_skill(e, b, false, false);
                } else {
                    if i == v.staged.len() {
                        self.rect(b, 0x70c600, 207);
                    }
                    self.iv_name([31, y + 5, 110, 21], 0x424242, "- - -", 0.);
                }
                self.rect([0, y + step - 1, 244, 1], 0x313131, 255);
            }
            if notice {
                // The dialogue owns the lower portion. Keep only the two
                // read-only lists above it and retire all entry hit boxes.
                for (i, e) in entries.iter().enumerate().skip(first).take(5) {
                    let y = top + (i - first) as i32 * step;
                    self.inherit_skill(
                        e,
                        [right, y, width, step - 1],
                        i == v.row,
                        v.staged.iter().any(|s| s.id == e.id),
                    );
                }
                return;
            }
            self.scroll_track([499, 284, 21, 252], first, 8, entries.len());
        }
        let learn_width = if confirm || v.upcoming.len() > 4 {
            520
        } else {
            244
        };
        let band = top + step * 8;
        self.rect([0, band, learn_width, 25], 0xff9e00, 255);
        self.iv_name(
            [8, band + 1, learn_width - 16, 23],
            0,
            "Learnable Skills",
            if confirm { 0.5 } else { 0. },
        );
        for (i, &icon) in v.upcoming.iter().enumerate() {
            let x = 6 + i as i32 * 58;
            self.rect([x, band + 26, 55, 34], 0xffffff, 180);
            self.art.sprite(
                &mut self.canvas,
                "icon",
                1,
                icon,
                [x + 2, band + 30, 26, 26],
                1.,
            );
            self.iv_text([x + 29, band + 28, 25, 30], 0, "?", 0.5);
        }
        for i in 0..8 {
            let y = top + i * step;
            if confirm && i >= v.capacity as i32 {
                self.rect([right, y, width, step], 0, 136);
            }
            self.rect([right, y + step - 1, width, 1], 0x333333, 255);
        }
        for focus in [false, true] {
            for (i, e) in entries
                .iter()
                .enumerate()
                .skip(first)
                .take(8)
                .filter(|(i, _)| (*i == v.row) == focus)
            {
                let grow = (self.motion.lift(i) * 4.).round() as i32;
                let y = top + step * (i - first) as i32;
                let x = (right - grow * 3).max(0);
                let b = [x, y - grow, width + right - x, step - 1 + grow * 2];
                self.inherit_skill(
                    e,
                    b,
                    focus,
                    if confirm {
                        v.inherited[i]
                    } else {
                        v.staged.iter().any(|s| s.id == e.id)
                    },
                );
                self.hits.push((b, Intent::Move(i)));
            }
        }
        self.sheet_footer(&v.help, &[]);
    }
    pub(super) fn scan(&mut self, v: &crate::mido::Scan) {
        // Keep the central cylinder, Mido and the lower dialogue unobstructed.
        use crate::mido::Stamp;
        let display = v.display;
        if display.fade == 255 {
            return;
        }
        let first_key = self.hits.len();
        self.actions_at(&v.keys, 1252, 660);
        // The live Skip key enters on the lower image along with the cards.
        for i in first_key..self.hits.len() {
            self.rect(self.hits[i].0, 0, display.fade);
        }
        if display.done {
            // The new demon fills the screen and speaks while this phase persists.
            self.rect([1038, 14, 220, 44], 0, 225);
            self.art
                .sprite(&mut self.canvas, "fusion", 0, 542, [1048, 20, 200, 32], 1.);
            return;
        }
        let y = 68;
        let w = v.parents.len() as i32 * 158;
        let x = 1258 - w;
        self.rect([x, y, w, 298], 0, 242);
        self.art.sprite(
            &mut self.canvas,
            "fusion",
            0,
            518,
            [x + 8, y + 5, 240, 20],
            1.,
        );
        for (i, d) in v.parents.iter().enumerate() {
            let l = x + 158 * i as i32 + 2;
            let on = display.current == Some(i);
            let frame = if on {
                0x7edb1f
            } else if display.error() {
                0xfa4d56
            } else {
                0x626262
            };
            self.rect([l, y + 30, 154, 196], frame, 255);
            let area = [l + 3, y + 33, 148, 190];
            self.silver_paper(area);
            if display.error() {
                self.rect(area, 0xff676e, 96);
            }
            match display.cards[i] {
                Stamp::Portrait => {
                    self.art
                        .fusion_portrait(&mut self.canvas, d.id, area, 1., false);
                }
                stamp @ (Stamp::Error(a) | Stamp::Scanned(a)) => {
                    let error = matches!(stamp, Stamp::Error(_));
                    let opacity = f32::from(a) / 8.;
                    self.rect([l + 5, y + 106, 144, 36], 0, 31 * a);
                    self.rect(
                        [l + 8, y + 109, 138, 30],
                        if error { 0xe01216 } else { 0x676767 },
                        31 * a,
                    );
                    let arrow = if error { 497 } else { 494 };
                    for (index, rect) in [
                        (arrow, [l + 62, y + 86, 30, 21]),
                        (if error { 522 } else { 521 }, [l + 8, y + 110, 138, 28]),
                        (arrow + 1, [l + 62, y + 141, 30, 21]),
                    ] {
                        self.art
                            .sprite(&mut self.canvas, "fusion", 0, index, rect, opacity);
                    }
                }
            }
            self.rect([l + 3, y + 33, 148, 26], 0, 217);
            self.iv_name(
                [l + 6, y + 35, 142, 22],
                if on { LIME } else { PAPER },
                &d.name,
                0.5,
            );
            self.rect([l + 3, y + 197, 148, 26], 0, 211);
            self.iv_name([l + 6, y + 199, 29, 20], 0xffaa00, "Lv.", 0.);
            self.iv_number([l + 36, y + 198, 30, 22], PAPER, &d.level.to_string(), 0.);
            self.iv_name([l + 66, y + 199, 81, 20], PAPER, &d.race, 1.);
            self.rect(
                [l + 2, y + 228, 150, 28],
                if on {
                    0x7edb1f
                } else if display.error() {
                    0xffc7c7
                } else {
                    0xcecece
                },
                255,
            );
            if on {
                self.art.sprite(
                    &mut self.canvas,
                    "fusion",
                    0,
                    537,
                    [l + 61, y + 217, 32, 18],
                    1.,
                );
            }
            self.art.sprite(
                &mut self.canvas,
                "fusion",
                0,
                (if on { 533 } else { 528 }) + i as u16,
                [l + 40, y + 231, 74, 22],
                1.,
            );
        }
        if display.error() {
            self.art.sprite(
                &mut self.canvas,
                "fusion",
                0,
                543,
                [x + (w - 220) / 2, y + 261, 220, 32],
                1.,
            );
        } else {
            self.art.sprite(
                &mut self.canvas,
                "fusion",
                0,
                541,
                [x + (w - 200) / 2, y + 261, 200, 32],
                1.,
            );
            self.art.sprite(
                &mut self.canvas,
                "fusion",
                0,
                524,
                [x + w - 50, y + 268, 18, 18],
                1.,
            );
        }
        if display.fade != 0 {
            self.rect([x, y, w, 298], 0, display.fade);
        }
    }
    fn fusion_pledge(&mut self, v: &Page) {
        if v.pledge_fade == 255 {
            return;
        }
        self.rect([0, 216, 520, 246], 0, 255);
        self.iv_name([9, 220, 220, 22], 0xffad00, "Skills", 0.);
        self.silver_paper([0, 246, 520, 216]);
        let count = v.staged.len().clamp(1, 8) as i32;
        let h = (216 / count).min(38);
        for (i, e) in v.staged.iter().take(8).enumerate() {
            let y = 246 + i as i32 * h;
            self.inherit_skill(e, [0, y, 520, h - 1], i == v.row, v.inherited[i]);
            self.rect([0, y + h - 1, 520, 1], 0x666666, 255);
        }
        // Use the space below a short pledge for its affinity and range.
        let bottom = 246 + count * h;
        if bottom <= 404 {
            self.mido_help(0, 404, 520, &v.help);
            if bottom + 60 <= 404 && !v.upcoming.is_empty() {
                self.rect([0, bottom, 520, 24], 0xff9e00, 255);
                self.iv_title([5, bottom + 1, 510, 22], 0, "Learnable Skills");
                for (i, &icon) in v.upcoming.iter().enumerate() {
                    let x = 6 + i as i32 * 58;
                    self.art.sprite(
                        &mut self.canvas,
                        "icon",
                        1,
                        icon,
                        [x + 2, bottom + 29, 26, 26],
                        1.,
                    );
                    self.iv_text([x + 29, bottom + 27, 25, 30], 0, "?", 0.5);
                }
            }
        }
        if v.pledge_fade == 0 {
            self.actions_at(&v.keys, 515, 465);
        } else {
            self.rect([0, 216, 520, 246], 0, v.pledge_fade);
        }
    }
    fn recommended_sheet(&mut self, v: &Page) {
        self.fusion_band("Recommended", v);
        self.iv_name(
            [290, 220, 220, 22],
            PAPER,
            &format!("Fusion Lv. {}", v.limit),
            1.,
        );
        self.silver_paper([0, 246, 520, 366]);
        for (x, label) in [(0, "1st"), (174, "2nd"), (348, "Result")] {
            self.rect([x, 246, 172, 28], 0xff9c00, 255);
            self.iv_text([x, 248, 172, 24], 0, label, 0.5);
        }
        for (i, (pair, result)) in v.pairs.iter().zip(&v.results).take(3).enumerate() {
            let active = i == v.row;
            let y = 278 + 110 * i as i32;
            let b = [0, y, 520, 107];
            self.mido_row(b, active);
            for (j, d) in pair.iter().chain([result]).enumerate() {
                let x = 174 * j as i32;
                let ink = if active { PAPER } else { INK };
                self.fusion_eye(d, [x + 11, y + 8, 72, 36]);
                self.iv_name(
                    [x + 87, y + 15, 72, 21],
                    if active { 0xffb400 } else { 0x5a3510 },
                    &format!("Lv. {}", d.level),
                    0.,
                );
                self.iv_name([x + 11, y + 49, 153, 20], ink, &d.race, 0.);
                self.iv_name(
                    [x + 11, y + 74, 153, 24],
                    if active && j == 2 { LIME } else { ink },
                    &d.name,
                    0.,
                );
                if j == 2 && v.unregistered.get(i) == Some(&true) {
                    self.fusion_new(x + 94, y + 1, 54);
                }
                if j != 2 {
                    self.rect([x + 172, y + 5, 2, 97], 0x777777, 145);
                }
            }
            self.hits.push((b, Intent::Move(i)));
        }
        self.sheet_footer(&v.help, &[]);
    }

    fn fusion_new(&mut self, x: i32, y: i32, w: i32) {
        let h = w * 5 / 16;
        self.art
            .sprite(&mut self.canvas, "quest", 0, 151, [x, y, w, h], 1.);
        self.art.sprite(
            &mut self.canvas,
            "quest",
            0,
            150,
            [x + 1, y + 1, w * 5 / 6, h - 2],
            1.,
        );
    }
    pub(super) fn stock_mark(&mut self, [x, y, _, h]: Box2) {
        let r = (h / 4).clamp(6, 9);
        self.art.sprite(
            &mut self.canvas,
            "fusion",
            0,
            91,
            [x - r, y - r, r * 2, r * 2],
            1.,
        );
    }
    fn ingredient_eye(&mut self, d: &Demon, rect: Box2) {
        self.fusion_eye(d, rect);
        if !d.stock && d.name != "???" {
            let [x, y, w, h] = rect;
            let r = (h / 4).clamp(6, 9);
            self.art.sprite(
                &mut self.canvas,
                "fusion",
                0,
                90,
                [x + w - 2 * r, y + h - 2 * r, r * 2, r * 2],
                1.,
            );
        }
    }
    fn fusion_eye(&mut self, d: &Demon, rect: Box2) {
        if d.name == "???" {
            // First cell of faceiconall: the blue unidentified demon.
            self.art.eye_key(&mut self.canvas, 1, rect, 1.);
        } else {
            self.art.eye(&mut self.canvas, d.id, rect, 1.);
            if d.stock {
                self.stock_mark(rect);
            }
        }
    }
    fn recommended(&mut self, v: &Page) {
        // Keep the entire lobby, including lifted commands, to the right
        // of the full head swing. The longest reach is at 16:10.
        let left = 862;
        let width = 404;
        self.mido_header(
            left,
            20,
            width,
            "Recommended",
            &format!("Fusion Lv. {}", v.limit),
        );
        let count = v.pairs.len().min(v.results.len()).min(3);
        for (i, (pair, d)) in v.pairs.iter().zip(&v.results).take(count).enumerate() {
            let y = 56 + 54 * i as i32;
            let bounds = [left, y, width, 54];
            self.mido_row(bounds, false);
            for (j, source) in pair.iter().enumerate() {
                self.fusion_eye(source, [left + 10 + 84 * j as i32, y + 12, 60, 30]);
            }
            self.text([left + 68, y, 26, 54], INK, 24., "+");
            self.text([left + 152, y, 26, 54], INK, 24., "=");
            self.recommended_result(left, y, d, v.unregistered.get(i) == Some(&true));
            if v.tag == "mido" {
                self.hits.push((bounds, Intent::Preview(i)));
            }
        }
        if count == 0 {
            self.silver_paper([left, 56, width, 54]);
            self.iv_text(
                [left + 6, 69, width - 12, 28],
                0,
                "There are no candidates.",
                0.5,
            );
        }
        let commands = 88 + 54 * count.max(1) as i32;
        let n = v.rows.len() as i32;
        for (i, label) in v.rows.iter().enumerate() {
            let x = left + width / 2 - 50 * n + 100 * i as i32;
            // It comes from beyond the panel, and is not chosen on the way.
            let way = self.rail.way(i, self.tick);
            let on = i == v.row && way == 0.;
            let lift = if way == 0. { self.motion.lift(i) } else { 0. };
            let y = commands - (lift * 14.).round() as i32;
            let place = [x, y, 97, 102];
            let x = x + (way * width as f32 / 320.).round() as i32;
            let b = [x, y, 97, 102];
            self.rect(b, if on { LIME } else { 0x0b0d0e }, 245);
            self.art
                .command(&mut self.canvas, label, false, [x + 20, y + 7, 57, 57], on);
            self.iv_name(
                [x + 2, y + 69, 93, 25],
                if on { INK } else { PAPER },
                if label == "Register" {
                    "Overwrite"
                } else {
                    label
                },
                0.5,
            );
            self.hits.push((place, Intent::Camp(i)));
        }
        self.mido_help(left, commands + 106, width, &v.help);
    }
    fn result_cards(&mut self, v: &Page) {
        let n = v.results.len() as i32;
        // Split four candidates around Mido, leaving his face and speech clear.
        for (i, d) in v.results.iter().enumerate() {
            let x = match (n, i) {
                (1, _) | (2, 0) => 116,
                (2, 1) => 967,
                (_, 0) => 19,
                (_, 1) => 225,
                (_, 2) => 855,
                _ => 1061,
            };
            let y = 75 - (14. * self.motion.lift(i)).round() as i32;
            let b = [x, y, 199, 311];
            let on = i == v.row;
            self.rect(b, if on { LIME } else { 0xf2a000 }, 255);
            self.rect([x + 3, y + 3, 193, 305], 0x070709, 255);
            self.text(
                [x + 3, y + 2, 193, 35],
                if d.stock {
                    0xb0b0b0
                } else if on {
                    LIME
                } else {
                    PAPER
                },
                30.,
                &d.name,
            );
            let hidden = d.name == "???";
            self.silver_paper([x + 4, y + 38, 191, 228]);
            self.art.fusion_portrait(
                &mut self.canvas,
                d.id,
                [x + 4, y + 38, 191, 228],
                if hidden {
                    0.43
                } else if d.level > v.limit {
                    0.66
                } else {
                    1.
                },
                hidden,
            );
            if hidden {
                self.iv_text([x + 4, y + 127, 191, 46], 0, "???", 0.5);
            }
            if v.unregistered[i] {
                self.fusion_new(x + 4, y + 240, 78);
            }
            self.text(
                [x + 3, y + 267, 78, 41],
                if d.level > v.limit { 0xff725b } else { GOLD },
                26.,
                &format!("Lv.{}", d.level),
            );
            self.text([x + 81, y + 267, 115, 41], PAPER, 25., &d.race);
            self.hits.push((b, Intent::Camp(v.start + i)));
        }
    }
    fn search_mido(&mut self, v: &Page) {
        let sheet = v.tag == "fusion_sort" && !v.pairs.is_empty();
        let (x, y, w) = if sheet { (16, 225, 504) } else { (20, 20, 426) };
        let total = v.total.max(v.rows.len());
        let tail = if v.tag == "fusion_sort" {
            String::new()
        } else {
            format!("Lv. {}    {}/{}", v.limit, v.start + v.row + 1, total)
        };
        self.mido_header(
            x,
            y,
            w,
            if v.special && v.tag == "fusion_result" {
                "Special"
            } else {
                &v.heading
            },
            &tail,
        );
        let cards = v.horizontal && v.tag == "fusion_result";
        if cards {
            self.result_cards(v);
        } else {
            if let Some((labels, parent)) = &v.parent {
                self.mido_header(834, 20, 426, "Conditions", "");
                for (i, label) in labels.iter().enumerate() {
                    let b = [834, 56 + 40 * i as i32, 426, 40];
                    self.mido_row(b, false);
                    self.align(b, if i == *parent { 0x81390a } else { INK }, 26., label, 0.);
                }
            }
            for (i, label) in v.rows.iter().enumerate() {
                let on = i == v.row;
                let xx = x - (self.motion.lift(i) * 12.).round() as i32;
                let yy = y + 36 + 40 * i as i32;
                let b = [xx, yy, w + x - xx, 40];
                let fg = if on { LIME } else { INK };
                self.mido_row(b, on);
                self.hits.push((b, Intent::Move(v.start + i)));
                if v.tag == "fusion_result" {
                    let d = &v.results[i];
                    self.fusion_eye(d, [xx + 6, yy + 5, 60, 30]);
                    self.text(
                        [x + 68, yy, 54, 40],
                        if d.level > v.limit { 0xdb4729 } else { fg },
                        27.,
                        &d.level.to_string(),
                    );
                    self.iv_name([x + 122, yy + 9, 98, 22], fg, &d.race, 0.);
                    let name_ink = match (d.stock, on) {
                        (true, true) => 0xb0b0b0,
                        (true, false) => 0x606060,
                        _ => fg,
                    };
                    self.iv_text([x + 223, yy + 7, 141, 26], name_ink, &d.name, 0.);
                    if v.unregistered[i] {
                        self.fusion_new(x + 365, yy + 10, 60);
                    }
                } else if let Some(value) = v.values.get(i).filter(|s| !s.is_empty()) {
                    self.align([xx + 5, yy, x + 226 - xx, 40], fg, 26., label, 0.);
                    self.rect([x + 232, yy + 2, 191, 36], 0x272528, 255);
                    self.align(
                        [x + 232, yy + 2, 191, 36],
                        if on { LIME } else { PAPER },
                        25.,
                        value,
                        1.,
                    );
                } else {
                    self.align([xx + 5, yy, w - 10, 40], fg, 27., label, 0.);
                }
            }
        }
        let foot = if cards {
            392
        } else {
            y + 36 + v.rows.len() as i32 * 40
        };
        self.mido_help(x, foot, w, &v.help);
    }
    pub(super) fn mido(&mut self, v: &Page) {
        let kind = popup::Kind::mido(v);
        let area = match kind {
            popup::Kind::Other => return self.mido_page(v),
            popup::Kind::Lobby => [640, 0, 640, 500],
            _ => [0, 0, 1280, 720],
        };
        self.enter_page(kind, area, |ui| ui.mido_page(v));
    }

    fn mido_page(&mut self, v: &Page) {
        let start = self.hits.len();
        match v.tag {
            "fusion_pledge" => return self.fusion_pledge(v),
            "fusion_recommended" => self.recommended_sheet(v),
            "fusion_special" | "fusion_special_notice" => self.special_components(v),
            "fusion_pairs" | "fusion_notice" | "fusion_open" => self.combinations(v),
            "fusion_skill_notice" => {
                self.inheritance(v);
                self.actions_at(&v.keys, 515, 430);
                return;
            }
            "fusion_inherit" | "fusion_confirm" => self.inheritance(v),
            "mido" | "fusion_method" | "compendium_method" => self.recommended(v),
            _ => self.search_mido(v),
        }
        if v.tag == "fusion_open" {
            self.hits.truncate(start);
            return;
        }
        if matches!(v.tag, "fusion_notice" | "fusion_special_notice") {
            self.actions_at(&v.keys, 515, 469);
            self.hits.truncate(start);
            return;
        }
        if v.sheet() {
            self.actions_at(&v.keys, 515, 676);
        } else {
            self.actions_at(&v.keys, 1258, 438);
        }
        if v.transitioning() {
            self.hits.truncate(start);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Controls;
    use zakuro_core::services::hid::InputState;

    fn sample() -> Demon {
        Demon {
            stock: false,
            id: 1,
            level: 11,
            name: "???".into(),
            race: "Megami".into(),
        }
    }

    #[test]
    fn only_live_special_fusion_components_can_confirm() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut inputs = Controls::default();
        let mut page = Page {
            tag: "fusion_special",
            phase: 27,
            special: true,
            components: vec![sample(); 4],
            results: vec![sample()],
            rows: vec!["???".into()],
            keys: vec![Action(Pad::A, "OK")],
            charges: vec![Some(0)],
            ..Page::default()
        };
        let pick = |ui: &Ui| ui.hit((128. / 1280., 455. / 720.), false);
        for (tick, tag, phase, enabled) in [
            (1, "fusion_special", 27, true),
            (2, "fusion_special_notice", 27, false),
            (3, "fusion_special", 33, false),
        ] {
            page.tag = tag;
            page.phase = phase;
            let v = View::Mido(page.clone());
            ui.update(&v, tick, None);
            assert_eq!(pick(&ui), enabled.then_some(Intent::Move(0)));
            let mut input = InputState::default();
            inputs.apply(&v, &mut input, Some(Intent::Move(0)));
            assert_eq!(input.buttons.contains(Pad::A), enabled);
        }
    }
    #[test]
    fn browsing_confirmed_skills_cannot_press_fusion() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut controls = Controls::default();
        let entry = crate::battle::Entry {
            rank: 0,
            name: "Dia".into(),
            icon: None,
            detail: "5 MP".into(),
            id: Some(7),
        };
        let mut page = Page {
            tag: "fusion_confirm",
            phase: 19,
            special: true,
            capacity: 4,
            rows: vec!["Dia".into(), "Patra".into()],
            results: vec![sample()],
            staged: vec![entry.clone(), entry],
            keys: vec![Action(Pad::A, "Fusion")],
            ..Page::default()
        };
        let view = View::Mido(page.clone());
        ui.update(&view, 1, None);
        let click = |ui: &Ui, x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
        assert_eq!(click(&ui, 1200., 34.), None);
        let mut i = InputState::default();
        controls.apply(&view, &mut i, click(&ui, 230., 300.));
        assert_eq!(i.buttons, Pad::DOWN);
        page.row = 1;
        let view = View::Mido(page);
        for t in 2..16 {
            ui.update(&view, t, None);
            let mut i = InputState::default();
            controls.apply(&view, &mut i, None);
            assert!(!i.buttons.contains(Pad::A));
        }
        let mut i = InputState::default();
        controls.apply(&view, &mut i, click(&ui, 230., 300.));
        assert!(i.buttons.is_empty());
        controls.apply(&view, &mut i, click(&ui, 490., 694.));
        assert_eq!(i.buttons, Pad::A);
    }
    #[test]
    fn pledge_fades_the_paper_and_retires_hits_before_scan() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut page = Page {
            tag: "fusion_pledge",
            keys: vec![Action(Pad::X, "Skip")],
            ..Page::default()
        };
        for (frame, fade) in [0, 128, 255, 255, 0].into_iter().enumerate() {
            page.pledge_fade = fade;
            ui.update(&View::Mido(page.clone()), frame as u64 + 1, None);
            assert_eq!(ui.hits.is_empty(), fade != 0);
            if fade == 255 {
                assert!(ui.canvas.data().iter().all(|&c| c == 0));
            } else {
                let pixel = ui.canvas.pixel(20, 300).unwrap();
                assert_eq!(pixel.alpha(), 255);
                assert!(pixel.red() <= 255 - fade);
            }
        }
    }
    #[test]
    fn owned_special_result_can_still_be_inspected_in_both_layouts() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let result = Demon {
            name: "Black Frost".into(),
            stock: true,
            ..sample()
        };
        let mut page = Page {
            tag: "fusion_result",
            phase: 26,
            special: true,
            total: 1,
            rows: vec![result.name.clone()],
            results: vec![result],
            unregistered: vec![false],
            ..Default::default()
        };
        for (tick, horizontal, intent) in [(1, false, Intent::Move(0)), (2, true, Intent::Camp(0))]
        {
            page.horizontal = horizontal;
            let view = View::Mido(page.clone());
            ui.update(&view, tick, None);
            let hit = ui.hit(
                (170. / 1280., if horizontal { 160. } else { 75. } / 720.),
                false,
            );
            assert_eq!(hit, Some(intent));
            let mut input = InputState::default();
            Controls::default().apply(&view, &mut input, hit);
            assert_eq!(input.buttons, Pad::A);
        }
    }
    #[test]
    fn switched_results_use_absolute_hits_after_scrolling() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut page = Page {
            tag: "fusion_result",
            phase: 11,
            total: 34,
            start: 3,
            row: 0,
            horizontal: true,
            rows: vec!["Name".into(); 4],
            results: vec![sample(); 4],
            unregistered: vec![false, true, true, true],
            ..Page::default()
        };
        for (tick, (horizontal, first, row, x, y, goal, key)) in [
            (true, 3, 0, 310., 200., Intent::Camp(4), Pad::RIGHT),
            (false, 0, 3, 160., 190., Intent::Move(3), Pad::A),
            (true, 3, 2, 80., 200., Intent::Camp(3), Pad::LEFT),
        ]
        .into_iter()
        .enumerate()
        {
            page.horizontal = horizontal;
            page.start = first;
            page.row = row;
            let view = View::Mido(page.clone());
            ui.update(&view, 10 + tick as u64, None);
            let hit = ui.hit((x / 1280., y / 720.), false);
            assert_eq!(hit, Some(goal));
            let mut input = InputState::default();
            Controls::default().apply(&view, &mut input, hit);
            assert_eq!(input.buttons, key);
        }
    }
    #[test]
    fn recommendation_hits_follow_the_right_hand_paper_and_only_live_rows() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut page = Page {
            tag: "mido",
            phase: 2,
            horizontal: true,
            rows: ["Fusion", "Book", "Status", "Talk"]
                .map(String::from)
                .to_vec(),
            ..Page::default()
        };
        for n in 0..=3 {
            page.results = vec![sample(); n];
            page.pairs = vec![[sample(), sample()]; n];
            ui.update(&View::Mido(page.clone()), n as u64 + 1, None);
            for i in 0..3 {
                let y = (82. + 54. * i as f32) / 720.;
                assert_eq!(ui.hit((128. / 1280., y), false), None);
                let hit = ui.hit((1050. / 1280., y), false);
                if i < n {
                    assert_eq!(hit, Some(Intent::Preview(i)));
                } else {
                    assert!(!matches!(hit, Some(Intent::Preview(_))));
                }
            }
            let y = (130. + 54. * n.max(1) as f32) / 720.;
            for i in 0..4 {
                let x = (912. + 100. * i as f32) / 1280.;
                assert_eq!(ui.hit((x, y), false), Some(Intent::Camp(i)));
            }
        }
    }
}
