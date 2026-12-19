use super::*;
use crate::mido::{Demon, Page};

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
    fn component(&mut self, x: i32, y: i32, d: &Demon, on: bool, book: bool) {
        self.art
            .eye(&mut self.canvas, d.id, [x, y + 10, 64, 32], 1.);
        self.align(
            [x + 65, y, 157, 27],
            if on { LIME } else { INK },
            27.,
            &d.name,
            0.,
        );
        let info = format!("Lv.{}  {}", d.level, d.race);
        self.align(
            [x + 65, y + 25, if book { 105 } else { 161 }, 24],
            if on { PAPER } else { 0x383238 },
            22.,
            &info,
            0.,
        );
        if book {
            self.rect([x + 170, y + 26, 50, 22], 0x57266f, 255);
            self.text([x + 170, y + 26, 50, 22], PAPER, 19., "Book");
        }
    }
    fn combinations(&mut self, v: &Page) {
        let notice = v.tag == "fusion_notice";
        // The guest slides three groups on in sequence. Keep the left
        // edge covered until each band no longer contains the outgoing NPC.
        if v.reveal > 21 {
            if v.reveal <= 27 {
                self.rect([0, 70, 267, 146], INK, 255);
            }
            self.rect([267, 70, 253, 146], INK, 255);
        }
        let count = if notice { 4 } else { 7 };
        let first = v
            .row
            .saturating_sub(count / 2)
            .min(v.pairs.len().saturating_sub(count));
        self.mido_header(
            0,
            216,
            520,
            "Combination",
            &format!("{} / {}", v.row + 1, v.pairs.len()),
        );
        for (i, pair) in v.pairs.iter().enumerate().skip(first).take(count) {
            let on = i == v.row;
            let x = 12 - (12. * self.motion.lift(i)).round() as i32;
            let y = 252 + 51 * (i - first) as i32;
            let b = [x, y, 520 - x, 51];
            self.mido_row(b, on);
            let from = &v.rows[i];
            self.component(
                x + 8,
                y,
                &pair[0],
                on,
                from.starts_with("Left") || from.starts_with("Both"),
            );
            self.text([239, y, 38, 51], if on { GOLD } else { INK }, 28., "+");
            self.component(
                282,
                y,
                &pair[1],
                on,
                from.starts_with("Right") || from.starts_with("Both"),
            );
            if !notice {
                self.hits.push((b, Intent::Move(i)));
            }
        }
    }
    fn inheritance(&mut self, v: &Page) {
        let confirm = v.tag == "fusion_confirm";
        let entries = if confirm { &v.staged } else { &v.candidates };
        let first = v.row.saturating_sub(6).min(entries.len().saturating_sub(8));
        let right = if confirm { 0 } else { 246 };
        if !confirm {
            self.mido_header(0, 216, 242, "Inheriting", &v.staged.len().to_string());
            for (i, e) in v.staged.iter().enumerate().take(8) {
                self.move_row(e, [0, 252 + 44 * i as i32, 242, 43], false);
            }
            if v.staged.len() < 8 {
                let y = 252 + 44 * v.staged.len() as i32;
                self.rect([0, y, 242, 43], LIME, 255);
                self.text([0, y, 242, 43], INK, 28., "···");
            }
        }
        self.mido_header(
            right,
            216,
            520 - right,
            if confirm { "Skills" } else { "Parent Skills" },
            &format!("{} / {}", v.row + 1, entries.len()),
        );
        for (i, e) in entries.iter().enumerate().skip(first).take(8) {
            let y = 252 + 44 * (i - first) as i32;
            let x = right + 10 - (10. * self.motion.lift(i)).round() as i32;
            let b = [x, y, 520 - x, 43];
            self.move_row(e, b, i == v.row);
            if !confirm && v.staged.contains(e) {
                self.rect([x + 1, y + 1, 5, 41], 0xffad00, 255);
            }
            self.hits.push((b, Intent::Move(i)));
        }
        self.mido_help(0, 609, 520, &v.help);
    }
    fn recommended(&mut self, v: &Page) {
        self.mido_header(
            20,
            20,
            430,
            "Recommended",
            &format!("Fusion Lv. {}", v.limit),
        );
        for (i, (pair, d)) in v.pairs.iter().zip(&v.results).take(3).enumerate() {
            let y = 56 + 54 * i as i32;
            self.mido_row([20, y, 430, 54], false);
            for (j, source) in pair.iter().enumerate() {
                self.art.eye(
                    &mut self.canvas,
                    source.id,
                    [30 + 86 * j as i32, y + 12, 60, 30],
                    1.,
                );
            }
            self.text([89, y, 27, 54], INK, 24., "+");
            self.text([177, y, 29, 54], INK, 24., "=");
            self.component(215, y, d, false, false);
        }
        let n = v.rows.len() as i32;
        for (i, label) in v.rows.iter().enumerate() {
            let x = 235 - 53 * n + 106 * i as i32;
            let y = 250 - (self.motion.lift(i) * 14.).round() as i32;
            let b = [x, y, 103, 102];
            let on = i == v.row;
            self.rect(b, if on { LIME } else { 0x0b0d0e }, 245);
            self.art
                .command(&mut self.canvas, label, false, [x + 23, y + 7, 57, 57], on);
            self.text(
                [x, y + 64, 103, 36],
                if on { INK } else { PAPER },
                28.,
                label,
            );
            self.hits.push((b, Intent::Camp(i)));
        }
        self.mido_help(20, 356, 430, &v.help);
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
                if on { LIME } else { PAPER },
                30.,
                &d.name,
            );
            self.mido_row([x + 4, y + 38, 191, 228], false);
            self.art.fusion_portrait(
                &mut self.canvas,
                d.id,
                [x + 4, y + 38, 191, 228],
                if d.level > v.limit { 0.66 } else { 1. },
            );
            if v.unregistered[i] {
                self.rect([x + 4, y + 236, 66, 30], 0xa71305, 255);
                self.text([x + 4, y + 236, 66, 30], PAPER, 24., "NEW");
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
        self.mido_header(x, y, w, &v.heading, &tail);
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
                    self.art
                        .eye(&mut self.canvas, d.id, [xx + 6, yy + 5, 60, 30], 1.);
                    self.text(
                        [x + 68, yy, 54, 40],
                        if d.level > v.limit { 0xdb4729 } else { fg },
                        27.,
                        &d.level.to_string(),
                    );
                    self.align([x + 122, yy, 101, 40], fg, 24., &d.race, 0.);
                    self.align([x + 223, yy, 141, 40], fg, 27., label, 0.);
                    if v.unregistered[i] {
                        self.rect([x + 365, yy + 5, 60, 30], 0xab190b, 255);
                        self.text([x + 365, yy + 5, 60, 30], PAPER, 23., "NEW");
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
        let start = self.hits.len();
        let sheet = matches!(
            v.tag,
            "fusion_pairs" | "fusion_notice" | "fusion_inherit" | "fusion_confirm"
        ) || v.tag == "fusion_sort" && !v.pairs.is_empty();
        match v.tag {
            "fusion_pairs" | "fusion_notice" | "fusion_open" => self.combinations(v),
            "fusion_inherit" | "fusion_confirm" => self.inheritance(v),
            "mido" | "fusion_method" | "compendium_method" => self.recommended(v),
            _ => self.search_mido(v),
        }
        if v.tag == "fusion_open" {
            self.hits.truncate(start);
            return;
        }
        if sheet {
            self.actions_at(&v.keys, 515, 676);
        } else {
            self.actions_at(&v.keys, 1258, 438);
        }
        if matches!(v.phase, 9 | 16 | 31 | 33) || v.tag == "fusion_notice" {
            self.hits.truncate(start);
        }
    }
}
