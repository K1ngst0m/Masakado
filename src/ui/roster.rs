//! IV's two roster bands and stock masks use different drawing orders.
//! A retained cursor is independent of availability and party membership.
use super::*;
use crate::{
    pages::Hero,
    stock::{Cell, Stock},
};

// The guest pages large cards after twelve slots. The single-screen
// sheets show all unlocked slots. Reserve clickable space for trailing
// empty rows without making the occupied rows needlessly small.
pub(super) fn stock_bands(order: &[Option<u8>], height: i32, limit: i32) -> [(i32, i32); 6] {
    let rows = order.len().div_ceil(4).max(1) as i32;
    let occupied = order
        .iter()
        .rposition(Option::is_some)
        .map_or(0, |i| (i / 4 + 1) as i32);
    let mut filled = (height / rows).min(limit);
    let mut empty = filled;
    if rows > 3 && occupied > 0 && occupied < rows && limit * rows > height {
        filled = ((height - 20 * (rows - occupied)) / occupied).min(limit);
        empty = (height - filled * occupied) / (rows - occupied);
    }
    let mut y = 0;
    std::array::from_fn(|i| {
        let step = if (i as i32) < occupied { filled } else { empty };
        let top = y;
        y += step;
        (top, step)
    })
}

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
    pub(super) fn roster_card(
        &mut self,
        g: &Stock,
        cell: Cell,
        area @ [x, y, w, h]: Box2,
        unit: Option<&Hero>,
    ) {
        let selected = g.selected == Some(cell);
        let source = g.source == Some(cell);
        let deployed = g.deployed(cell);
        let dim = !source && g.dimmed & (1 << cell.index()) != 0;
        let compact = g.compact || h < 58;
        let glow = if source {
            Some(0xffff49)
        } else if selected {
            Some(0xa3ff20)
        } else {
            None
        };
        if let Some(u) = unit {
            self.art.sprite(
                &mut self.canvas,
                "partypanel",
                2,
                u16::from(compact),
                area,
                1.,
            );
            if compact {
                self.small_roster_card(area, u, deployed, glow);
            } else {
                self.large_roster_card(area, u, deployed, glow);
            }
            // The guest's eligibility mask describes who can benefit,
            // not everyone in the spell's range. Keep the scope visible
            // on healthy allies without granting any extra click targets.
            let in_range = matches!(g.phase, 10 | 20)
                && g.recipients.is_some()
                && !deployed
                && !u.knocked_out();
            if dim {
                self.rect(area, 0x767676, if in_range { 85 } else { 145 });
                if selected {
                    self.rect(area, 0xa6ff23, 85);
                }
            }
            if in_range && !g.group_target(cell) {
                self.rect(area, 0x95f123, 25);
                self.roster_edge(area, 0xa2e149);
            }
        } else {
            self.rect(area, 0xffffff, 63);
            if let Some(color) = glow {
                self.rect(area, color, 165);
            }
            if matches!(cell, Cell::Party(_)) {
                let height = (h - 4).min((w - 10) * 20 / 64).min(48);
                let width = height * 64 / 20;
                self.art.sprite(
                    &mut self.canvas,
                    "partypanel",
                    0,
                    if compact { 77 } else { 14 },
                    [x + (w - width) / 2, y + (h - height) / 2, width, height],
                    1.,
                );
            }
        }
        if source {
            // The source is committed, even if it was an empty party slot.
            self.roster_edge(area, 0xffff87);
        }
    }

    fn roster_edge(&mut self, [x, y, w, h]: Box2, color: u32) {
        for b in [
            [x, y, w, 2],
            [x, y + h - 2, w, 2],
            [x, y, 2, h],
            [x + w - 2, y, 2, h],
        ] {
            self.rect(b, color, 255);
        }
    }

    pub(super) fn roster_cursor(&mut self, [x, y, w, h]: Box2) {
        // Allow the sprite's six-texel glow to fall outside the label and last digit.
        let sx = (w * 6 + 38) / 77;
        let sy = (h * 6 + 19) / 39;
        self.art.sprite(
            &mut self.canvas,
            "partypanel",
            0,
            16,
            [x - sx, y - sy, w + 2 * sx, h + 2 * sy],
            1.,
        );
    }

    fn roster_party_label(&mut self, [x, y, w, h]: Box2) {
        let height = h.min(w * 20 / 42).min(49);
        let width = height * 42 / 20;
        self.art.sprite(
            &mut self.canvas,
            "partypanel",
            0,
            12,
            [x + (w - width) / 2, y + (h - height) / 2, width, height],
            1.,
        );
    }

    fn large_roster_card(
        &mut self,
        b @ [x, y, w, h]: Box2,
        u: &Hero,
        deployed: bool,
        glow: Option<u32>,
    ) {
        let wide = w > 160;
        let head = h * 11 / 39;
        let body = y + head;
        let left = w * 29 / 77;
        let right = x + w - 5;
        let well = [x + left, body, w - left - 2, h - head - 2];
        if let Some(color) = glow {
            self.rect(well, color, 151);
        }
        self.art.sprite(&mut self.canvas, "partypanel", 0, 2, b, 1.);
        let (level_y, level_h) = if wide {
            // On the full camp screen use the left end of the nameplate
            // for Lv. This releases the whole area below it for the eye.
            self.iv_text(
                [x + left, y, w - left - 4, head.max(20)],
                0xffffff,
                &u.name,
                0.5,
            );
            let eye = (h - head - 4).min((left - 6) / 2);
            self.unit_eye(
                u,
                [
                    x + (left - 2 * eye) / 2,
                    body + (h - head - eye) / 2,
                    2 * eye,
                    eye,
                ],
            );
            (y + (head - 26).max(0) / 2 + 1, (head - 2).min(24))
        } else {
            self.iv_name([x + 3, y + 2, w - 6, head - 3], 0xffffff, &u.name, 0.5);
            let eye = ((h - head) * 4 / 7).min(left / 2 - 1);
            self.unit_eye(u, [x + 3, y + h - eye - 3, 2 * eye, eye]);
            let level_h = (h - head - eye - 4).min(18);
            (body + (h - head - eye - 4 - level_h) / 2, level_h)
        };
        let mid = x + left / 2;
        if let Some(icon) = u.badge(self.conditions.visible) {
            self.art.sprite(
                &mut self.canvas,
                "icon",
                0,
                icon,
                [x + 3, level_y, level_h, level_h],
                1.,
            );
        } else {
            let d = ((left / 2 - 5) / 2).min(level_h * 2 / 3);
            self.art.sprite(
                &mut self.canvas,
                "partypanel",
                0,
                3,
                [x + 3, level_y + (level_h - d) / 2, 2 * d, d],
                1.,
            );
        }
        self.iv_number(
            [mid, level_y, left / 2 - if wide { 7 } else { 2 }, level_h],
            0xffffff,
            &u.level.to_string(),
            1.,
        );
        if deployed {
            self.roster_party_label(well);
            return;
        }
        if wide {
            self.camp_vitals(well, u);
            return;
        }
        // Sprite 4 contains both empty gauges. Their 34×2 fill runs
        // start at (9,5) and (9,15) on the 45×19 sheet.
        let bar = [x + left, body + 2, well[2], well[3] - 4];
        self.art
            .sprite(&mut self.canvas, "partypanel", 0, 4, bar, 1.);
        for (j, (value, max)) in [(u.hp, u.max_hp), (u.mp, u.max_mp)].into_iter().enumerate() {
            let low = j == 0 && crate::pages::low_hp(value, max);
            let y = bar[1] + j as i32 * bar[3] * 10 / 19;
            let height = bar[3] * 6 / 19;
            let width = bar[2] * 34 / 45;
            let pixels = width * i32::from(value.min(max)) / i32::from(max.max(1));
            if pixels != 0 {
                let top = bar[1] + (5 + 10 * j as i32) * bar[3] / 19;
                let end = bar[1] + (7 + 10 * j as i32) * bar[3] / 19;
                self.art.sprite(
                    &mut self.canvas,
                    "partypanel",
                    0,
                    if low {
                        7
                    } else if j == 0 {
                        5
                    } else {
                        9
                    },
                    [bar[0] + bar[2] * 9 / 45, top, pixels, end - top],
                    1.,
                );
            }
            let digits = value.to_string();
            let width = (digits.len() as i32 * height * 7 / 12 + 3).min(bar[2] * 2 / 3);
            let area = [right - width, y - 2, width, height + 1];
            self.rect(area, 0, 255);
            self.iv_number(area, if low { 0xff3931 } else { 0xffffff }, &digits, 1.);
        }
    }

    // The two labels and bars use IV's own sprites. Give the live
    // value priority over the maximum, especially a red single digit.
    fn camp_vitals(&mut self, [x, y, w, h]: Box2, u: &Hero) {
        let line = h / 2;
        let gauge = (line / 5).clamp(4, 7);
        let size = (line - gauge - 1).min(27);
        let label = size.min(21);
        for (i, (current, max)) in [(u.hp, u.max_hp), (u.mp, u.max_mp)].into_iter().enumerate() {
            let top = y + i as i32 * line + (line - gauge - size) / 2;
            let low = i == 0 && crate::pages::low_hp(current, max);
            self.art.sprite(
                &mut self.canvas,
                "battlelow",
                0,
                6 + i as u16,
                [x + 2, top + (size - label) / 2, label * 12 / 7, label],
                1.,
            );
            let max_size = (size - 4).max(14);
            let max_w = (max.to_string().len() as i32 + 1) * max_size * 7 / 12 + 5;
            let split = x + w - max_w;
            let ink = if low { 0xff3931 } else { 0xffffff };
            self.rect([x + 42, top, w - 42, size], 0, 255);
            self.iv_number(
                [x + 42, top, split - x - 42, size],
                ink,
                &current.to_string(),
                1.,
            );
            self.iv_number(
                [split, top + size - max_size, max_w - 2, max_size],
                0xffffff,
                &format!("/{max}"),
                1.,
            );
            let bar = [x + 3, top + size, w - 6, gauge];
            self.art
                .sprite(&mut self.canvas, "battlelow", 0, 8, bar, 1.);
            let width = bar[2] * i32::from(current.min(max)) / i32::from(max.max(1));
            if width > 0 {
                self.art.sprite(
                    &mut self.canvas,
                    "partypanel",
                    0,
                    if low {
                        7
                    } else if i == 0 {
                        5
                    } else {
                        9
                    },
                    [bar[0], bar[1], width, gauge],
                    1.,
                );
            }
        }
    }

    fn small_roster_card(
        &mut self,
        [x, y, w, h]: Box2,
        u: &Hero,
        deployed: bool,
        glow: Option<u32>,
    ) {
        if let Some(color) = glow {
            self.rect([x, y, w, h], color, 142);
        }
        if w > 160 && h >= 60 {
            self.camp_compact([x, y, w, h], u, deployed);
            return;
        }
        let eye = (h - 4).min(if w > 160 { 38 } else { 30 });
        self.unit_eye(u, [x + 2, y + (h - eye) / 2, eye * 2, eye]);
        let left = x + eye * 2 + 3;
        let right = x + w - 4;
        let l = if w > 160 {
            let end = right - 86;
            self.iv_name(
                [left + 3, y + (h - 24) / 2, end - left - 6, 24],
                0,
                &u.name,
                0.,
            );
            end
        } else {
            left
        };
        if deployed {
            self.roster_party_label([l, y, right - l, h]);
            return;
        }
        let d = (h - 12).clamp(14, 21);
        let y0 = y + (h - d - 14).max(4) / 2;
        if let Some(icon) = u.badge(self.conditions.visible) {
            self.art
                .sprite(&mut self.canvas, "icon", 0, icon, [l + 2, y0, d, d], 1.);
        } else {
            self.art.sprite(
                &mut self.canvas,
                "partypanel",
                0,
                63,
                [l, y0, right - l, d],
                1.,
            );
        }
        self.iv_number(
            [l + d, y0, right - l - d - 3, d],
            0,
            &u.level.to_string(),
            1.,
        );
        let height = ((h - d - 4) / 2).clamp(3, 7);
        for (i, (value, max)) in [(u.hp, u.max_hp), (u.mp, u.max_mp)].into_iter().enumerate() {
            let top = (y0 + d + 1).min(y + h - 2 * height - 1) + i as i32 * height;
            let width = (right - l - 2) * i32::from(value.min(max)) / i32::from(max.max(1));
            self.rect([l, top, right - l, height], 0, 255);
            if width > 0 {
                self.art.sprite(
                    &mut self.canvas,
                    "partypanel",
                    0,
                    if i == 1 {
                        9
                    } else if crate::pages::low_hp(value, max) {
                        7
                    } else {
                        5
                    },
                    [l + 1, top + 1, width, height - 2],
                    1.,
                );
            }
        }
    }
    fn camp_compact(&mut self, [x, y, w, h]: Box2, u: &Hero, deployed: bool) {
        let eye = (h - 8).min(55);
        self.unit_eye(u, [x + 4, y + (h - eye) / 2, eye * 2, eye]);
        let left = x + 2 * eye + 9;
        let right = x + w - 6;
        let height = h.min(80);
        let top = y + (h - height) / 2;
        let head = (height / 3).min(28);
        self.iv_text([left, top + 1, right - left, head], 0, &u.name, 0.5);
        let bottom = top + head + 2;
        if deployed {
            self.roster_party_label([left, bottom, right - left, height - head - 4]);
            return;
        }
        let line = (height - head - 4) / 2;
        let d = line.min(22);
        let mid = bottom + line - d / 2;
        if let Some(icon) = u.badge(self.conditions.visible) {
            self.art
                .sprite(&mut self.canvas, "icon", 0, icon, [left, mid, d, d], 1.);
        } else {
            self.art.sprite(
                &mut self.canvas,
                "partypanel",
                0,
                63,
                [left, mid, 59, d],
                1.,
            );
        }
        self.iv_number([left + d, mid, 59 - d, d], 0, &u.level.to_string(), 1.);
        for (i, (current, max)) in [(u.hp, u.max_hp), (u.mp, u.max_mp)].into_iter().enumerate() {
            let low = i == 0 && crate::pages::low_hp(current, max);
            let y = bottom + i as i32 * line;
            let gauge = [left + 65, y + line / 2 - 4, right - left - 105, 8];
            self.rect(gauge, 0, 255);
            let fill = (gauge[2] - 2) * i32::from(current.min(max)) / i32::from(max.max(1));
            if fill > 0 {
                self.art.sprite(
                    &mut self.canvas,
                    "partypanel",
                    0,
                    if low {
                        7
                    } else if i == 0 {
                        5
                    } else {
                        9
                    },
                    [gauge[0] + 1, gauge[1] + 1, fill, 6],
                    1.,
                );
            }
            self.iv_number(
                [right - 39, y, 39, d],
                if low { 0xb00000 } else { 0 },
                &current.to_string(),
                1.,
            );
        }
    }
}

#[cfg(test)]
mod condition_tests {
    use super::*;

    #[test]
    fn full_width_stock_keeps_empty_destinations_inside_the_sheet() {
        for capacity in 1..=24 {
            for count in 0..=capacity {
                let mut order = vec![None; capacity];
                if count > 0 {
                    order[count - 1] = Some(3);
                }
                for (height, limit) in [(254, 82), (290, 44), (202, 101), (202, 67)] {
                    let bands = stock_bands(&order, height, limit);
                    let mut bottom = 0;
                    for &(y, step) in bands.iter().take(capacity.div_ceil(4)) {
                        assert_eq!(y, bottom);
                        assert!((20..=limit).contains(&step));
                        bottom = y + step;
                    }
                    assert!(bottom <= height);
                    if capacity == 24 && count == 5 && limit == 82 {
                        assert!(bands[1].1 >= 77);
                    }
                }
            }
        }
    }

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
