//! IV's two roster bands and stock masks use different drawing orders.
//! A retained cursor is independent of availability and party membership.
use super::*;
use crate::{camp::Camp, pages::Hero, stock::Cell};

impl Hero {
    // Pulinpa persists through both damage rolls. IV replaces it with
    // the KO cross only when the condition changes after the last hit.
    pub(super) fn knocked_out(&self) -> bool {
        self.hp == 0 && self.ailments & 0x40 == 0
    }
    pub(super) fn badges(&self) -> impl Iterator<Item = u16> {
        let alive = !self.knocked_out();
        [
            (!alive).then_some(5),
            (alive && self.ailments & 0x80 != 0).then_some(0),
            (alive && self.ailments & 0x40 != 0).then_some(1),
            (alive && self.ailments & 0x20 != 0).then_some(2),
            (alive && self.ailments & 0x200 != 0).then_some(4),
            (alive && self.smirk).then_some(8),
        ]
        .into_iter()
        .flatten()
    }
    pub(super) fn badge(&self, alternate: u32) -> Option<u16> {
        let mut icons = self.badges();
        let first = icons.next();
        if alternate & (1 << self.unit) != 0 {
            icons.next().or(first)
        } else {
            first
        }
    }
    pub(super) fn tint(&self, alternate: u32) -> Option<[u8; 3]> {
        // Medusa's gaze tints the portrait without adding a badge.
        if self.hp != 0 && self.ailments & 0x100 != 0 {
            return Some([239, 213, 35]);
        }
        match self.badge(alternate) {
            Some(0) => Some([79, 221, 228]),
            Some(1) => Some([246, 29, 255]),
            Some(2) => Some([183, 83, 211]),
            Some(4) => Some([128, 100, 14]),
            _ => None,
        }
    }
}

// IV cycles the selected ailment every 48 display ticks. Combat publishes
// it by party position. Camp repeats deployed units in sorted stock order.
#[derive(Default)]
pub(super) struct Conditions {
    history: [u32; 4],
    pub(super) visible: u32,
}
impl Conditions {
    pub(super) fn sample(
        &mut self,
        view: &View,
        m: &zakuro_core::memory::Memory,
        frame: u64,
    ) -> bool {
        use crate::game::ptr;
        let mut mask = 0;
        match view {
            View::Battle(b) => {
                if let Some(base) = ptr(m, 0x439ca8) {
                    for (slot, h) in &b.members {
                        if h.ailments == 0x220
                            && m.plain_read32(base + 0x597c + 4 * *slot as u32) == Some(1)
                        {
                            mask |= 1 << h.unit;
                        }
                    }
                }
            }
            View::Camp(_) | View::Status(_) | View::Skills(_) => {
                if let Some(grid) = ptr(m, 0x43dcf0) {
                    for i in 0..28 {
                        let Some(row) = ptr(m, grid + 0x6c8 + i * 4) else {
                            continue;
                        };
                        if m.plain_read32(row + 0x38) != Some(i)
                            || m.plain_read32(row + 0x1c) != Some(1)
                        {
                            continue;
                        }
                        if let Some(id) = m.plain_read32(row + 0x34) {
                            let unit = id.wrapping_add(1);
                            if unit <= 24 {
                                mask |= 1 << unit;
                            }
                        }
                    }
                }
            }
            _ => (),
        }
        self.advance(frame, mask)
    }

    fn advance(&mut self, frame: u64, mask: u32) -> bool {
        let next = std::mem::replace(&mut self.history[frame as usize % 4], mask);
        std::mem::replace(&mut self.visible, next) != next
    }
}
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
        let tone = h.tint(self.conditions.visible);
        if tone.is_some() || h.hp == 0 {
            self.eye.fill(tiny_skia::Color::TRANSPARENT);
            self.art.eye(&mut self.eye, h.species, [0, 0, 32, 16], 1.);
            for p in self.eye.data_mut().chunks_exact_mut(4) {
                if h.hp == 0 {
                    let gray =
                        ((u16::from(p[0]) + 2 * u16::from(p[1]) + u16::from(p[2])) / 6) as u8;
                    p[..3].fill(gray);
                } else if let Some(tone) = tone {
                    for (c, weight) in p[..3].iter_mut().zip(tone) {
                        *c = ((u16::from(*c) * u16::from(weight) + 127) / 255) as u8;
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
        if let Some(icon) = h.badge(self.conditions.visible) {
            self.art.sprite(
                &mut self.canvas,
                "icon",
                0,
                icon,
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
            let low = j == 0 && crate::pages::low_hp(value, max);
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

#[cfg(test)]
mod condition_tests {
    use super::*;

    #[test]
    fn simultaneous_ailments_follow_the_stock_record_through_the_display_delay() {
        let mut c = Conditions::default();
        let mut h = Hero {
            species: 249,
            smirk: false,
            ailments: 0x220,
            unit: 3,
            name: "Napaea".into(),
            hp: 65,
            max_hp: 81,
            mp: 83,
            max_mp: 83,
            level: 8,
        };
        assert_eq!(h.badges().collect::<Vec<_>>(), [2, 4]);
        for t in 31110..31166 {
            let changed = c.advance(t, if t < 31158 { 1 << 3 } else { 0 });
            assert_eq!(changed, matches!(t, 31114 | 31162));
            let sick = (31114..31162).contains(&t);
            assert_eq!(h.badge(c.visible), Some(if sick { 4 } else { 2 }));
        }
        assert_eq!(h.badge(1 << 2), Some(2));
        h.ailments = 0x80;
        assert_eq!(h.badge(0), Some(0));
        assert_eq!(h.tint(0), Some([79, 221, 228]));
        h.ailments = 0x100;
        assert_eq!(h.badge(0), None);
        assert_eq!(h.tint(0), Some([239, 213, 35]));
        h.ailments = 0x200;
        assert_eq!(h.badge(0), Some(4));
        h.ailments = 0;
        assert_eq!(h.tint(1 << 3), None);
        h.hp = 0;
        h.ailments = 0x40;
        assert_eq!(h.badges().collect::<Vec<_>>(), [1]);
        assert_eq!(h.tint(0), Some([246, 29, 255]));
        h.ailments = 0x220;
        assert_eq!(h.badges().collect::<Vec<_>>(), [5]);
        assert_eq!(h.tint(1 << 3), None);
    }
}
