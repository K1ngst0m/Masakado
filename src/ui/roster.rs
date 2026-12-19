//! IV's two roster bands and stock masks use different drawing orders.
//! A retained cursor is independent of availability and party membership.
use super::*;
use crate::{camp::Camp, pages::Hero, stock::Cell};
impl Ui {
    pub(super) fn band(&mut self, y: i32, label: &str, counts: Option<(usize, usize)>) {
        let stock = counts.is_some();
        for (x, index) in [(42, 30), (640, 31)] {
            self.art.sprite(
                &mut self.canvas,
                "partypanel",
                0,
                index,
                [x, y, 598, 34],
                1.,
            );
        }
        if stock {
            self.rect([42, y, 1196, 34], 0, 240);
        }
        self.iv_text(
            [537, y + 2, 206, 30],
            if stock { 0xffffff } else { 0 },
            label,
            0.5,
        );
        if let Some((n, cap)) = counts {
            self.iv_number([756, y + 5, 106, 24], 0xffb100, &format!("{n}/{cap}"), 0.);
        }
    }
    pub(super) fn unit_eye(&mut self, h: &Hero, b: Box2) {
        if h.poisoned || h.hp == 0 {
            self.eye.fill(tiny_skia::Color::TRANSPARENT);
            self.art.eye(&mut self.eye, h.species, [0, 0, 32, 16], 1.);
            for p in self.eye.data_mut().chunks_exact_mut(4) {
                if h.hp == 0 {
                    let gray =
                        ((u16::from(p[0]) + 2 * u16::from(p[1]) + u16::from(p[2])) / 6) as u8;
                    p[..3].fill(gray);
                } else {
                    for (c, weight) in p[..3].iter_mut().zip([72, 33, 82]) {
                        *c = ((u16::from(*c) * weight + 50) / 100) as u8;
                    }
                }
            }
            crate::iv_art::blit(&mut self.canvas, &self.eye, b, 1.);
        } else {
            self.art.eye(&mut self.canvas, h.species, b, 1.);
        }
    }
    fn roster_unit(&mut self, b @ [x, y, w, height]: Box2, h: &Hero) {
        self.art.sprite(&mut self.canvas, "partypanel", 2, 0, b, 1.);
        self.art
            .sprite(&mut self.canvas, "partypanel", 0, 2, b, 0.94);
        self.iv_name([x + 4, y + 2, w - 8, 24], 0xffffff, &h.name, 0.5);
        self.unit_eye(h, [x + 5, y + height - 48, 91, 45]);
        if h.hp == 0 || h.poisoned || h.smirk {
            self.art.sprite(
                &mut self.canvas,
                "icon",
                0,
                if h.hp == 0 {
                    5
                } else if h.poisoned {
                    2
                } else {
                    8
                },
                [x + 8, y + 26, 24, 24],
                1.,
            );
        } else {
            self.art.sprite(
                &mut self.canvas,
                "partypanel",
                0,
                3,
                [x + 9, y + 31, 30, 15],
                1.,
            );
        }
        self.iv_number([x + 42, y + 25, 45, 23], 0xffffff, &h.level.to_string(), 1.);
        for (j, (value, max)) in [(h.hp, h.max_hp), (h.mp, h.max_mp)].into_iter().enumerate() {
            let top = y + 27 + j as i32 * 34;
            let low = j == 0 && 5 * u32::from(value) <= u32::from(max);
            self.art.sprite(
                &mut self.canvas,
                "battlelow",
                0,
                6 + j as u16,
                [x + 99, top + 5, 28, 17],
                1.,
            );
            self.iv_number(
                [x + 130, top, 138, 24],
                if low { 0xff3931 } else { 0 },
                &format!("{value}/{max}"),
                1.,
            );
            self.art.sprite(
                &mut self.canvas,
                "battlelow",
                0,
                8,
                [x + 107, top + 24, 162, 6],
                1.,
            );
            let n = 162 * i32::from(value) / i32::from(max.max(1));
            if n > 0 {
                self.art.sprite(
                    &mut self.canvas,
                    "battlelow",
                    0,
                    if low {
                        11
                    } else if j == 0 {
                        10
                    } else {
                        14
                    },
                    [x + 107, top + 24, n, 6],
                    1.,
                );
            }
        }
    }
    pub(super) fn camp_cell(
        &mut self,
        c: &Camp,
        cell: Cell,
        y: i32,
        height: i32,
        h: Option<&Hero>,
        deployed: bool,
    ) {
        let x = 52 + (cell.index() % 4) as i32 * 300;
        let selected = Some(cell) == c.stock.selected;
        let source = Some(cell) == c.stock.source;
        let eligible = c
            .stock
            .recipients
            .is_none_or(|mask| mask & (1 << cell.index()) != 0);
        let b = [x, y, 276, height];
        if let Some(h) = h {
            if height >= 94 {
                self.roster_unit(b, h);
            } else {
                self.art
                    .sprite(&mut self.canvas, "partypanel", 2, 0, b, 0.95);
                self.rect(b, 0, 186);
                self.unit_eye(h, [x + 2, y + (height - 26) / 2, 52, 26]);
                self.iv_name(
                    [x + 59, y + (height - 22) / 2, 142, 22],
                    0xffffff,
                    &h.name,
                    0.,
                );
                self.iv_name(
                    [x + 204, y + (height - 18) / 2, 68, 18],
                    0xffffff,
                    &format!("Lv.{}", h.level),
                    1.,
                );
            }
            if deployed || !eligible {
                self.rect(b, 0x636363, 150);
            }
            if deployed {
                let label_h = height.min(40);
                self.art.sprite(
                    &mut self.canvas,
                    "partypanel",
                    0,
                    12,
                    [
                        x + 138 - label_h,
                        y + (height - label_h) / 2,
                        2 * label_h,
                        label_h,
                    ],
                    1.,
                );
            }
        } else {
            self.rect(b, 0xf0f0f0, 55);
            if matches!(cell, Cell::Party(_)) || selected {
                let h = height.min(40);
                self.art.sprite(
                    &mut self.canvas,
                    "partypanel",
                    0,
                    14,
                    [x + 74, y + (height - h) / 2, 128, h],
                    0.98,
                );
            }
        }
        if c.stock.selected.is_some()
            && !c.keys.is_empty()
            && matches!(
                (c.stock.phase, cell),
                (8, _) | (4, Cell::Party(1..=3)) | (6, Cell::Stock(_))
            )
        {
            self.hits.push((b, Intent::Roster(cell)));
        }
        if source {
            self.art
                .sprite(&mut self.canvas, "partypanel", 0, 78, b, 1.);
        }
        if selected {
            if c.stock.phase == 19 {
                self.rect(b, 0x36e7ff, 108);
            } else if !eligible {
                self.rect(b, 0x97f815, 76);
            }
            self.art.sprite(
                &mut self.canvas,
                "partypanel",
                0,
                16,
                [x - 20, y - 12, 316, height + 24],
                1.,
            );
        }
    }
}
