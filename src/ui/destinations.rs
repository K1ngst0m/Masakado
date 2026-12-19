use super::*;
use crate::{quest::Challenges, town::Town};

impl Ui {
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
    fn quest_body(&mut self, body: &[Vec<(String, bool)>]) {
        let mut px = (290. / body.len().max(1) as f32).clamp(20., 34.);
        let width = |s: &str| {
            let font = self.font.as_scaled(32.);
            s.chars()
                .map(|ch| font.h_advance(font.glyph_id(ch)))
                .sum::<f32>()
        };
        for line in body {
            let w = line.iter().map(|(s, _)| width(s)).sum::<f32>();
            px = px.min(734. * 32. / w.max(1.));
        }
        let line_height = (px * 1.17).min(326. / body.len().max(1) as f32).round() as i32;
        for (i, line) in body.iter().enumerate() {
            let mut x = 47.;
            let y = 213 + i as i32 * line_height;
            for (text, red) in line {
                let font = self.font.as_scaled(px);
                let w = text
                    .chars()
                    .map(|ch| font.h_advance(font.glyph_id(ch)))
                    .sum::<f32>();
                self.align(
                    [x as i32, y, w.ceil() as i32 + 13, line_height],
                    if *red { 0xb11d08 } else { INK },
                    px,
                    text,
                    0.,
                );
                x += w;
            }
        }
    }
    pub(super) fn challenges(&mut self, v: &Challenges) {
        self.canvas
            .data_mut()
            .copy_from_slice(self.panel.backdrop.data());
        let selected = &v.rows[v.row];
        let sheet = &v.sheet;
        self.rect([28, 36, 778, 587], 0xf4f1eb, 255);
        self.art.sprite(
            &mut self.canvas,
            "partypanel",
            2,
            0,
            [28, 36, 778, 587],
            0.15,
        );
        self.rect([28, 36, 778, 53], 0x08090b, 255);
        self.align([42, 36, 537, 53], PAPER, 36., &selected.name, 0.);
        for i in 0..8 {
            self.art.sprite(
                &mut self.canvas,
                "quest",
                0,
                if i < sheet.stars { 5 } else { 6 },
                [580 + i as i32 * 27, 50, 25, 25],
                1.,
            );
        }
        self.rect([28, 89, 778, 43], 0x28282b, 255);
        self.rect([28, 89, 382, 43], 0xffa000, 255);
        for i in 0..21 {
            self.rect([410, 89 + i, 21 - i, 43 - i * 2], 0xffa000, 255);
        }
        self.text([35, 89, 98, 43], INK, 25., "Client");
        self.align([132, 89, 271, 43], INK, 29., &sheet.client, 0.);
        self.text([433, 89, 109, 43], GOLD, 25., "Reward");
        self.align([542, 89, 252, 43], PAPER, 28., &sheet.reward, 0.);
        self.rect([28, 132, 778, 72], PAPER, 244);
        self.rect([28, 132, 111, 72], 0x343031, 255);
        self.text([28, 132, 111, 72], PAPER, 28., "Task");
        for (i, line) in sheet.task.lines().take(2).enumerate() {
            self.align(
                [
                    145,
                    132 + 35 * i as i32,
                    657,
                    if sheet.task.contains('\n') { 36 } else { 72 },
                ],
                INK,
                30.,
                line,
                0.,
            );
        }
        self.rect([28, 201, 778, 4], INK, 255);
        self.quest_body(&sheet.body);
        if selected.done || selected.status == "Taken" {
            self.art.sprite(
                &mut self.canvas,
                "quest",
                0,
                if selected.done { 43 } else { 42 },
                [563, 535, 222, 81],
                0.83,
            );
        }
        self.align([42, 551, 500, 50], INK, 29., &sheet.tally, 0.);
        self.rect([28, 621, 778, 3], 0xffa000, 255);
        self.rect([825, 36, 428, 53], INK, 255);
        self.align(
            [832, 36, 304, 53],
            GOLD,
            31.,
            if v.main {
                "Main Quest"
            } else {
                "Challenge Quest"
            },
            0.,
        );
        self.align(
            [1126, 36, 121, 53],
            PAPER,
            25.,
            &format!("{} / {}", v.start + v.row + 1, v.total),
            1.,
        );
        self.rect([825, 89, 428, 34], 0xffa000, 255);
        self.text([825, 89, 303, 34], INK, 26., "Quest");
        self.text(
            [1128, 89, 125, 34],
            INK,
            25.,
            if v.main { "Progress" } else { "Status" },
        );
        let step = if v.rows.len() > 9 { 49 } else { 54 };
        for (i, r) in v.rows.iter().enumerate() {
            let y = 123 + i as i32 * step;
            let on = i == v.row && v.sort.is_none();
            self.destination(
                [825, y, 428, step],
                "",
                i,
                on,
                v.sort.is_none() && !v.switching,
            );
            let mut left = 850;
            if r.new {
                self.rect([842, y + step / 2 - 12, 53, 24], 0xb40b08, 255);
                self.text([840, y + step / 2 - 13, 57, 26], 0xffef4a, 21., "NEW");
                left = 897;
            }
            let right = if r.status.is_empty() { 1249 } else { 1152 };
            let fg = if on { LIME } else { INK };
            if r.name.len() > ((right - left) / 13) as usize {
                let split = r
                    .name
                    .match_indices(' ')
                    .min_by_key(|(k, _)| k.abs_diff(r.name.len() / 2))
                    .map(|(k, _)| k)
                    .unwrap_or(r.name.len());
                let (a, b) = r.name.split_at(split);
                for (k, part) in [a, b.trim()].iter().enumerate() {
                    self.align(
                        [left, y + (step / 2) * k as i32, right - left, step / 2],
                        fg,
                        24.,
                        part,
                        0.,
                    )
                }
            } else {
                self.align([left, y, right - left, step], fg, 27., &r.name, 0.);
            }
            if !r.status.is_empty() {
                let (bg, text) = match r.status {
                    "Delivery" => (0x712e8e, PAPER),
                    "Done" => (0x19191c, 0xffb639),
                    _ => (0x9cfa65, INK),
                };
                self.rect([1153, y + step / 2 - 15, 94, 30], bg, 255);
                self.text([1153, y + step / 2 - 15, 94, 30], text, 23., r.status);
            }
        }
        if let Some(row) = v.sort {
            self.rect([815, 29, 447, 596], INK, 163);
            self.rect([864, 155, 347, 42], 0xffa000, 255);
            self.text([864, 155, 347, 42], INK, 29., "Sort");
            for (i, label) in ["Time", "Type", "Difficulty", "Incomplete", "Repeatable"]
                .iter()
                .enumerate()
            {
                self.destination(
                    [864, 197 + i as i32 * 49, 347, 49],
                    label,
                    i,
                    i == row,
                    true,
                );
            }
            self.travel_help([28, 629, 778, 82], &v.help);
        } else {
            let tab = if sheet.brief { "Brief" } else { "Info" };
            self.rect([28, 624, 125, 38], 0x91ef40, 255);
            self.text([28, 624, 125, 38], INK, 26., tab);
        }
        self.actions_at(&v.keys, 1253, 652);
    }
}
