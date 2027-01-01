//! IV's two roster bands and stock masks use different drawing orders.
//! A retained cursor is independent of availability and party membership.
use super::*;
use crate::{
    pages::Hero,
    stock::{Cell, Stock},
};

/// What is left of a card's parts while it cannot be chosen.
const FADED: f32 = 0.5;
/// The light left, of 255, on the portrait of one that has fallen, and the
/// red of its name: in full, and on a card that cannot be chosen. There the
/// lower screen has (165, 60, 57), which would be lost on our darker cards.
const FALLEN: u8 = 85;
const FALLEN_NAME: u32 = 0xde0c10;
const FALLEN_FADED: u32 = 0xe2504c;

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
    pub(super) fn band(
        &mut self,
        y: i32,
        label: &str,
        counts: Option<(usize, usize)>,
        faded: bool,
    ) {
        let stock = counts.is_some();
        let part = if faded { FADED } else { 1. };
        if stock {
            // The lower screen's dark one runs out at both ends too.
            for i in 0..38 {
                let alpha = (255. * part * (i as f32 + 0.5) / 38.) as u8;
                self.rect([42 + 6 * i, y, 6, 34], 0, alpha);
                self.rect([1232 - 6 * i, y, 6, 34], 0, alpha);
            }
            self.rect([270, y, 740, 34], 0, (255. * part) as u8);
        } else {
            for (x, index) in [(42, 30), (640, 31)] {
                let area = [x, y, 598, 34];
                self.art
                    .sprite(&mut self.canvas, "partypanel", 0, index, area, part);
            }
        }
        let ink = match (stock, faded) {
            (true, false) => 0xffffff,
            (true, true) => 0xadaaad,
            (false, false) => 0,
            (false, true) => 0x5a595a,
        };
        // The game has these two in a bolder hand.
        let own = match label {
            "Party" if !self.translate => Some(crate::iv_art::DARK_PARTY),
            "Stock" if !self.translate => Some(35),
            _ => None,
        };
        let strength = if faded { 0.62 } else { 1. };
        if !own.is_some_and(|index| {
            let area = [581, y, 117, 34];
            self.art
                .sprite(&mut self.canvas, "partypanel", 0, index, area, strength)
        }) {
            self.iv_text([537, y + 2, 206, 30], ink, label, 0.5);
        }
        if let Some((n, cap)) = counts {
            let ink = if faded { 0xc08a18 } else { 0xffa000 };
            self.iv_number([756, y + 5, 106, 24], ink, &format!("{n}/{cap}"), 0.);
        }
    }
    /// The same two on the sheet beside a portrait.
    pub(super) fn sheet_band(
        &mut self,
        [y, h]: [i32; 2],
        label: &str,
        counts: Option<(usize, usize)>,
    ) {
        let stock = counts.is_some();
        if stock {
            for i in 0..24 {
                let alpha = (255. * (i as f32 + 0.5) / 24.) as u8;
                self.rect([4 * i, y, 4, h], 0, alpha);
                self.rect([516 - 4 * i, y, 4, h], 0, alpha);
            }
            self.rect([96, y, 328, h], 0, 255);
        } else {
            for (x, index) in [(0, 30), (260, 31)] {
                self.art
                    .sprite(&mut self.canvas, "partypanel", 0, index, [x, y, 260, h], 1.);
            }
        }
        let index = if stock { 35 } else { crate::iv_art::DARK_PARTY };
        let wide = h * 117 / 34;
        let area = [260 - wide / 2, y, wide, h];
        if self.translate
            || !self
                .art
                .sprite(&mut self.canvas, "partypanel", 0, index, area, 1.)
        {
            let ink = if stock { 0xffffff } else { 0 };
            self.iv_text([160, y + 2, 200, h - 4], ink, label, 0.5);
        }
        if let Some((n, cap)) = counts {
            self.iv_number([348, y + 3, 90, h - 6], 0xffa000, &format!("{n}/{cap}"), 0.);
        }
    }
    /// The arrows at both ends of the stock's band while it has another page.
    pub(super) fn page_arrows(&mut self, g: &Stock, [x, y, w, h]: Box2, part: f32, live: bool) {
        if !g.paged() {
            return;
        }
        let wide = h * 18 / 10;
        let other = if g.page == 0 { 12 } else { 0 };
        for (left, index, column) in [(x, 36, 0), (x + w - wide, 37, 3)] {
            let area = [left, y, wide, h];
            self.art
                .sprite(&mut self.canvas, "partypanel", 0, index, area, part);
            let cell = Cell::Stock((other + column).min(g.capacity - 1));
            if live && crate::controls::focusable(g, cell) {
                self.hits.push((area, Intent::Roster(cell)));
            }
        }
    }
    /// Those of a demon that has fallen.
    pub(super) fn dark_eye(&mut self, species: u16, b: Box2) {
        self.eye_in(species, b, [FALLEN; 3], 1.);
    }
    pub(super) fn unit_eye(&mut self, h: &Hero, b: Box2) {
        self.unit_eye_at(h, b, 1.)
    }
    fn unit_eye_at(&mut self, h: &Hero, b: Box2, opacity: f32) {
        let tone = if h.hp == 0 {
            Some([FALLEN; 3])
        } else {
            h.tint(self.conditions.visible)
        };
        if let Some(tone) = tone {
            self.eye_in(h.species, b, tone, opacity);
        } else {
            self.art.eye(&mut self.canvas, h.species, b, opacity);
        }
    }
    fn eye_in(&mut self, species: u16, b: Box2, tone: [u8; 3], opacity: f32) {
        self.eye.fill(tiny_skia::Color::TRANSPARENT);
        let area = [0, 0, self.eye.width() as i32, self.eye.height() as i32];
        self.art.eye(&mut self.eye, species, area, 1.);
        for p in self.eye.data_mut().chunks_exact_mut(4) {
            for (c, weight) in p[..3].iter_mut().zip(tone) {
                *c = ((u16::from(*c) * u16::from(weight) + 127) / 255) as u8;
            }
        }
        crate::iv_art::blit(&mut self.canvas, &self.eye, b, opacity);
    }
    pub(super) fn roster_card(
        &mut self,
        g: &Stock,
        cell: Cell,
        area @ [x, y, w, h]: Box2,
        unit: Option<&Hero>,
        resting: bool,
    ) {
        let selected = g.selected == Some(cell);
        let source = g.source == Some(cell);
        let deployed = g.deployed(cell);
        let dim = !source && g.dimmed & (1 << cell.index()) != 0;
        let compact = g.compact || h < 58;
        // Nothing but the light is on it while the item or the skill works.
        let care = g.care.as_ref().filter(|_| !matches!(g.phase, 19 | 20));
        // One that was taken up to be moved is as green, but has no frame.
        // Whoever has the turn has one, and is not green for changing places.
        let taken = care.is_some_and(|care| source && care.caster != Some(cell));
        let picked = care.is_some() && (selected || taken || g.group_target(cell));
        let change = care.map_or([0; 2], |care| care.change(cell));
        let glow = if source && g.care.is_none() {
            Some((0xffff49, 151))
        } else if selected && g.care.is_none() {
            // Pale, inside the green rim.
            Some((0xffffb4, 235))
        } else {
            None
        };
        if let Some(u) = unit {
            // IV outlines the whole group, including full and fallen allies.
            // Only the recipient mask grants a hit or flashes a real gain.
            let in_range = matches!(g.phase, 10 | 20) && g.recipients.is_some() && !deployed;
            // Its parts are half gone while it cannot be chosen, and all of
            // them are while the menu's buttons have the focus.
            let faded = resting || dim && !in_range;
            if compact && w > 160 {
                self.pocket_card(area, u, deployed, glow, faded, change);
            } else if compact {
                self.art
                    .sprite(&mut self.canvas, "partypanel", 2, 1, area, 1.);
                if picked && !dim {
                    self.green_card(area, false);
                }
                self.small_roster_card(area, u, deployed, glow, change);
            } else {
                let green = picked && !faded;
                self.large_roster_card(area, u, deployed, (glow, green), faded, change);
            }
            if dim {
                if in_range {
                    self.rect(area, 0x767676, 85);
                } else if compact && w <= 160 {
                    self.rect(area, 0x767676, 145);
                }
                if picked && !in_range {
                    self.green_card(area, true);
                } else if selected && g.care.is_none() {
                    self.rect(area, 0xa6ff23, 85);
                }
            }
            if in_range && !g.group_target(cell) {
                self.rect(area, 0x95f123, 25);
                self.roster_edge(area, 0xa2e149);
            }
        } else {
            self.rect(area, 0xffffff, 128);
            if picked {
                self.green_card(area, true);
            } else if (source || selected) && g.care.is_none() {
                let color = if source { 0xffff49 } else { 0xa3ff20 };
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
                    if compact && resting { 0.8 } else { 1. },
                );
            }
        }
        if source && g.care.is_none() {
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

    /// The lower screen's card of 77 by 39, all of whose parts keep their
    /// shape. The room a wider one has over goes to the gauges.
    fn large_roster_card(
        &mut self,
        [x, y, w, h]: Box2,
        u: &Hero,
        deployed: bool,
        (glow, green): (Option<(u32, u8)>, bool),
        faded: bool,
        change: [i32; 2],
    ) {
        let part = if faded { FADED } else { 1. };
        let k = (w as f32 / 77.).min(h as f32 / 39.);
        let px = |v: f32| (v * k).round() as i32;
        let spare = h - px(39.);
        let head = px(11.) + spare / 4;
        let eye = [
            x + px(2.) + (w - px(77.)) / 16,
            y + h - px(17.),
            px(32.),
            px(16.),
        ];
        // The lower screen's reach over the light panel. Here they fit
        // beside it, with the same room on either side.
        let left = 2 * eye[0] + eye[2] - x;
        let edge = care::card_edge([x, y, w, h]);
        let well = [left, y + head, x + w - edge - left, h - head - edge];
        for j in 0..well[3] {
            let light = (200 + 40 * j / well[3].max(1)) as u32;
            let row = [well[0], well[1] + j, well[2], 1];
            self.rect(row, light * 0x010101, (244. * part) as u8);
        }
        if let Some((color, alpha)) = glow {
            self.rect(well, color, alpha);
        }
        for b in [
            [x, y, w, head],
            [x, well[1], left - x, h - head],
            [x + w - edge, well[1], edge, h - head],
            [left, y + h - edge, well[2], edge],
        ] {
            self.rect(b, 0x101410, (255. * part) as u8);
        }
        if green {
            self.green_card([x, y, w, h], false);
        }
        let ink = if faded { 0xadaaad } else { 0xffffff };
        let called = match (u.knocked_out(), faded) {
            (true, true) => FALLEN_FADED,
            (true, false) => FALLEN_NAME,
            _ => ink,
        };
        let name = px(9.5).clamp(18, 28);
        let title = [x + 2, y + (head - name) / 2, w - 4, name];
        if w > 160 {
            self.iv_strike(title, called, &u.name, 0.5, ink::Strike::Text, 1.);
        } else {
            self.iv_name(title, called, &u.name, 0.5);
        }
        self.unit_eye_at(
            u,
            eye,
            match (faded, deployed) {
                (true, true) => 0.42,
                (true, false) => 0.66,
                _ => 1.,
            },
        );
        self.eye_frame(u, eye, part);
        // The level, between the name and the eyes.
        let size = px(9.).min(eye[1] - well[1]);
        let top = well[1] + (eye[1] - well[1] - size) / 2;
        if let Some(icon) = u.badge(self.conditions.visible) {
            // It is taller than the level, and may reach over the name's bar.
            let side = px(12.).min(eye[1] - y - name);
            let high = well[1] + (eye[1] - well[1] - side) / 2;
            self.art.sprite(
                &mut self.canvas,
                "icon",
                0,
                icon,
                [eye[0], high, side, side],
                if faded { 0.7 } else { 1. },
            );
        } else {
            let d = px(6.);
            self.art.sprite(
                &mut self.canvas,
                "partypanel",
                0,
                3,
                [eye[0], top + size - d - px(1.), 2 * d, d],
                if faded { 0.45 } else { 0.75 },
            );
        }
        self.iv_number(
            [eye[0] + px(12.), top, eye[2] - px(12.), size],
            ink,
            &u.level.to_string(),
            1.,
        );
        if deployed {
            self.roster_party_label(well);
            return;
        }
        // The game's own labels and gauges, with only the gauges' middle
        // drawn out, and the outlined values over their ends.
        let (from, to) = (left + px(1.), x + w - px(2.));
        let gap = spare / 6;
        let top = well[1] + (well[3] - px(19.) - gap) / 2 - px(1.).min(spare);
        for (i, (value, max)) in [(u.hp, u.max_hp), (u.mp, u.max_mp)].into_iter().enumerate() {
            let low = i == 0 && crate::pages::low_hp(value, max);
            let y = top + i as i32 * (px(10.) + gap);
            let h = px(if i == 0 { 10. } else { 9. });
            let (start, end) = (from + px(16.), to - px(5.));
            for (j, (l, r)) in [(from, start), (start, end), (end, to)]
                .into_iter()
                .enumerate()
            {
                let index = crate::iv_art::GAUGES + 3 * i as u16 + j as u16;
                self.art.sprite(
                    &mut self.canvas,
                    "partypanel",
                    0,
                    index,
                    [l, y, r - l, h],
                    if faded { 0.62 } else { 1. },
                );
            }
            let room = to - px(2.) - from - px(9.);
            let full = room * i32::from(value.min(max)) / i32::from(max.max(1));
            if full > 0 {
                let index = match (i, low) {
                    (_, true) => 7,
                    (0, _) => 5,
                    _ => 9,
                };
                let fill = [from + px(9.), y + px(5.), full, px(7.) - px(5.)];
                self.art.sprite(
                    &mut self.canvas,
                    "partypanel",
                    0,
                    index,
                    fill,
                    if faded { 0.7 } else { 1. },
                );
            }
            let gauge = [from + px(9.), y + px(5.), room, px(7.) - px(5.)];
            let part = if faded { 0.7 } else { 1. };
            self.gauge_change(gauge, [value, max], change[i], part);
            self.outlined_number(
                [to - px(0.5), y - px(3.), px(10.)],
                value,
                low,
                if faded { 0.86 } else { 1. },
            );
        }
    }

    /// The frame of a portrait, as dark as the picture in it.
    fn eye_frame(&mut self, u: &Hero, eye: Box2, part: f32) {
        if u.hp != 0 {
            self.art
                .sprite(&mut self.canvas, "partypanel", 0, 64, eye, part);
        } else if let Some(frame) = self.art.layer("partypanel", 0, 64) {
            let mut frame = frame.clone();
            for p in frame.data_mut().chunks_exact_mut(4) {
                for c in &mut p[..3] {
                    *c = ((u16::from(*c) * u16::from(FALLEN) + 127) / 255) as u8;
                }
            }
            crate::iv_art::blit(&mut self.canvas, &frame, eye, part);
        }
    }

    /// The lower screen's small card of 70 by 18, with a portrait, the level
    /// and two gauges. The room a wider one has over goes to the gauges.
    fn pocket_card(
        &mut self,
        [x, y, w, h]: Box2,
        u: &Hero,
        deployed: bool,
        glow: Option<(u32, u8)>,
        faded: bool,
        change: [i32; 2],
    ) {
        let px = |v: f32| (v * h as f32 / 18.).round() as i32;
        let part = if faded { FADED } else { 1. };
        self.rect([x, y, w, h], 0xffffff, if faded { 92 } else { 235 });
        if let Some((color, alpha)) = glow {
            self.rect([x, y, w, h], color, alpha);
        }
        let eye = [x + px(7.), y, px(32.), px(16.)];
        self.unit_eye_at(
            u,
            eye,
            match (faded, deployed) {
                (true, true) => 0.42,
                (true, false) => 0.66,
                _ => 1.,
            },
        );
        self.eye_frame(u, eye, part);
        let spare = w - px(70.);
        if deployed {
            let word = [x + px(29.) + spare / 2, y, px(42.), px(20.)];
            self.art
                .sprite(&mut self.canvas, "partypanel", 0, 75, word, 0.85);
            return;
        }
        if let Some(icon) = u.badge(self.conditions.visible) {
            let side = px(12.);
            let part = if faded { 0.7 } else { 1. };
            self.art
                .sprite(&mut self.canvas, "icon", 0, icon, [x, y, side, side], part);
        }
        let right = x + w - px(1.);
        let plate = [right - px(26.), y + px(1.), px(26.), px(9.)];
        self.art
            .sprite(&mut self.canvas, "partypanel", 0, 63, plate, part);
        let ink = if faded { 0x5a595a } else { 0 };
        let level = [plate[0], plate[1] + px(0.5), plate[2] - px(2.), px(8.)];
        self.iv_number(level, ink, &u.level.to_string(), 1.);
        // Both gauges share one black strip, which reaches over the portrait.
        let left = x + px(35.);
        let strip = [left, y + px(12.), right - left, px(17.) - px(12.)];
        self.rect(strip, 0, (255. * part) as u8);
        let room = right - left - 2 * px(1.);
        for (i, (value, max)) in [(u.hp, u.max_hp), (u.mp, u.max_mp)].into_iter().enumerate() {
            let low = i == 0 && crate::pages::low_hp(value, max);
            let top = y + px(13. + 2. * i as f32);
            let gauge = [left + px(1.), top, room, y + px(14. + 2. * i as f32) - top];
            let full = room * i32::from(value.min(max)) / i32::from(max.max(1));
            if full > 0 {
                let index = match (i, low) {
                    (_, true) => 7,
                    (0, _) => 5,
                    _ => 9,
                };
                let fill = [gauge[0], top, full, gauge[3]];
                let part = if faded { 0.7 } else { 1. };
                self.art
                    .sprite(&mut self.canvas, "partypanel", 0, index, fill, part);
            }
            self.gauge_change(gauge, [value, max], change[i], part);
        }
    }

    /// Digits with a black rim, set as close as on the lower screen.
    fn outlined_number(&mut self, [right, y, h]: [i32; 3], value: u16, low: bool, part: f32) {
        let digits = value.to_string();
        let (wide, step) = ((h + 1) / 2, (h * 4 + 5) / 10);
        for (i, digit) in digits.bytes().enumerate() {
            let x = right - wide - (digits.len() - 1 - i) as i32 * step;
            let index = 48 + u16::from(digit - b'0') + if low { 100 } else { 0 };
            self.art.sprite(
                &mut self.canvas,
                "NUMBERFONT",
                1,
                index,
                [x, y, wide, h],
                part,
            );
        }
    }

    fn small_roster_card(
        &mut self,
        [x, y, w, h]: Box2,
        u: &Hero,
        deployed: bool,
        glow: Option<(u32, u8)>,
        change: [i32; 2],
    ) {
        if let Some((color, alpha)) = glow {
            self.rect([x, y, w, h], color, alpha);
        }
        let eye = (h - 4).min(30);
        self.unit_eye(u, [x + 2, y + (h - eye) / 2, eye * 2, eye]);
        let left = x + eye * 2 + 3;
        let right = x + w - 4;
        let l = left;
        if deployed {
            self.roster_party_label([l, y, right - l, h]);
            return;
        }
        let d = (h - 12).clamp(14, 21);
        let y0 = y + (h - d - 14).max(4) / 2;
        if let Some(icon) = u.badge(self.conditions.visible) {
            // On the corner of the portrait. The level keeps its label.
            let side = (h - 4).clamp(12, 20);
            let corner = [x, y + 2, side, side];
            self.art
                .sprite(&mut self.canvas, "icon", 0, icon, corner, 1.);
        }
        self.art.sprite(
            &mut self.canvas,
            "partypanel",
            0,
            63,
            [l, y0, right - l, d],
            1.,
        );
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
            let gauge = [l + 1, top + 1, right - l - 2, height - 2];
            self.gauge_change(gauge, [value, max], change[i], 1.);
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

#[test]
fn only_the_fallen_have_a_red_name() {
    let red = |hp: u16, area: Box2| {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        let hero = Hero {
            species: 1,
            smirk: false,
            ailments: 0,
            unit: 1,
            name: "Fuxi".into(),
            hp,
            max_hp: 60,
            mp: 54,
            max_mp: 54,
            level: 2,
        };
        let stock = Stock {
            materials: 0,
            page: 0,
            compact: false,
            capacity: 8,
            party: [None; 3],
            order: vec![Some(1)],
            selected: None,
            recipients: None,
            dimmed: 0,
            source: None,
            sort: None,
            phase: 1,
            care: None,
        };
        ui.roster_card(&stock, Cell::Stock(0), area, Some(&hero), false);
        let [_, r, g, b] = FALLEN_NAME.to_be_bytes();
        let ink = [r, g, b, 255];
        ui.layer().data().chunks_exact(4).any(|p| p == ink)
    };
    // Beside a portrait, and on the wide page.
    for area in [[6, 300, 124, 81], [42, 300, 290, 100]] {
        assert!(red(0, area));
        assert!(!red(30, area));
    }
}
