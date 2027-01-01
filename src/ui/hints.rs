use super::*;

const FADE: u64 = 12;
/// How high a key on the game's black band is.
const BAND_KEY: i32 = 36;

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) struct Hints {
    last: Option<u64>,
    pub(super) held: bool,
    alpha: u8,
    fast: bool,
    clear_ticks: u8,
    pub(super) relic_press: u8,
}

fn secondary(label: &str) -> bool {
    matches!(
        label,
        "OK" | "Cancel"
            | "Back"
            | "Exit"
            | "Next"
            | "Hide text"
            | "Effects"
            | "Camera"
            | "Attack"
            | "Menu"
            | "Map"
            | "Auto"
            | "Fast-forward"
    )
}

/// How the badge of a key is cut.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Round,
    Left,
    Right,
    Key,
}

/// The slots a row of framed keys has. Each key always is in its own, so that
/// neither another name nor another key next to it moves or resizes it.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Slots {
    /// All of the lower screen's, with a frame where there is no key.
    All,
    /// Those of a battle: five from R on, and that of L before them. Over a
    /// scene, so the frames without a key are only there next to Auto.
    Battle,
    /// The same with one for Y and X, where only one of them is ever used.
    Four,
}

/// From this width on, a name is in the middle of its key.
const WIDE_SLOT: i32 = 140;

/// Below this width, as beside Mido, there is hardly room for a name. The row
/// is lower then, in the proportions of the lower screen.
const NARROW_SLOT: i32 = 72;

/// Where a name is and how wide, in the middle or as near to it as its room
/// lets it be.
fn name_area([from, room]: [i32; 2], middle: i32, wide: Option<i32>) -> [i32; 2] {
    let wide = wide.unwrap_or(room).min(room);
    [(middle - wide / 2).clamp(from, from + room - wide), wide]
}

/// Where a key is in the lower screen's row.
fn slot_of(key: Pad) -> i32 {
    let row = [Pad::L, Pad::R, Pad::Y, Pad::X, Pad::B, Pad::A];
    row.iter().position(|k| *k == key).unwrap_or(0) as i32
}

impl Slots {
    fn count(self) -> i32 {
        match self {
            Self::All => 6,
            Self::Battle => 5,
            Self::Four => 4,
        }
    }

    /// The first slot of a key, and how many it takes.
    fn place(self, Action(key, label): &Action) -> [i32; 2] {
        match self {
            // These two are as wide as two on the lower screen.
            Self::All if *label == "Change Skill" => [2, 2],
            Self::All if *label == "Run Search" => [0, 2],
            Self::All => [slot_of(*key), 1],
            Self::Battle => [slot_of(*key) - 1, 1],
            Self::Four => [[0, 0, 1, 1, 2, 3][slot_of(*key) as usize], 1],
        }
    }
}

/// Where some of `count` slots are between two sides.
fn slot_area([left, right]: [i32; 2], count: i32, [first, wide]: [i32; 2]) -> [i32; 2] {
    const GAP: i32 = 4;
    let at = |i: i32| left + ((right + GAP - left) * i + count / 2) / count.max(1);
    [at(first), at(first + wide) - at(first) - GAP]
}

impl Ui {
    // During Hide text the outgoing box can still be presented for
    // two ticks. Reclaim its space only after it is gone, and give the
    // space back at the first sign of another line.
    pub(super) fn sample_dialogue_band(&mut self, clear: bool) {
        let was_lower = self.hints.clear_ticks == 3;
        self.hints.clear_ticks = if clear {
            (self.hints.clear_ticks + 1).min(3)
        } else {
            0
        };
        self.hints_changed |= self.hints.alpha != 0 && was_lower != (self.hints.clear_ticks == 3);
    }

    pub fn inspect(&mut self, frame: u64, view: &View, held: bool, buttons: Pad) {
        self.tabs.press(frame, buttons);
        let mut h = self.hints;
        h.held = held;
        if held {
            h.last = Some(frame);
        }
        let elapsed = h.last.map_or(FADE, |t| frame.saturating_sub(t));
        h.alpha = (FADE.saturating_sub(elapsed) * 255 / FADE) as u8;
        h.fast = view.fast_forward(buttons);
        // A click emits a single tick of A. Keep the press visible across skipped presents.
        h.relic_press = match view {
            View::Camp(c) if c.empty_relic_selected() && c.stock.phase != 0 => {
                if buttons.contains(Pad::A) {
                    10
                } else {
                    h.relic_press.saturating_sub(1)
                }
            }
            _ => 0,
        };
        self.animation[0] |= (h.relic_press > 0) != (self.hints.relic_press > 0);
        self.hints_changed |=
            (h.held, h.alpha, h.fast) != (self.hints.held, self.hints.alpha, self.hints.fast);
        self.hints = h;
    }

    // Use the selected pack's actual glyphs, including after rebinding.
    // The ROM font does not contain all four PlayStation shapes.
    pub(super) fn button_glyph(
        &mut self,
        legend: &str,
        [x, y, w, h]: Box2,
        color: u32,
        left: bool,
    ) -> bool {
        let Some(index) = self.bindings.ps_tile(legend) else {
            return false;
        };
        let Some(glyph) = self.art.layer("buttonhelp", 0, index) else {
            return false;
        };
        let side = w.min(h);
        let area = [
            if left { x } else { x + (w - side) / 2 },
            y + (h - side) / 2,
            side,
            side,
        ];
        let [_, r, g, b] = color.to_be_bytes();
        crate::iv_art::blit(
            &mut self.canvas,
            &crate::iv_art::tint(glyph.clone(), [r, g, b]),
            area,
            1.,
        )
    }

    // Widths of a key's cap, and of the cap with its label. Without a limit
    // the label gets the room its letters take, so that all are one size.
    fn key_size(
        &self,
        key: Pad,
        label: &str,
        paired: Option<Pad>,
        limit: Option<i32>,
    ) -> (i32, i32) {
        let count = |key| self.key(key).chars().count() as i32;
        let legend = count(key) + paired.map_or(0, |key| 1 + count(key));
        let cap = (12 * legend + 10).clamp(32, 118);
        let Some(limit) = limit else {
            let shown = self
                .strings
                .as_ref()
                .filter(|_| self.translate || label.contains('\x1f'))
                .map(|t| t.get(crate::i18n::binding(label)).into_owned());
            let shown = shown.as_deref().unwrap_or(label);
            let text = self.iv_font.key_label(shown);
            let text = text.unwrap_or(13 * shown.chars().count() as i32);
            return match self.squeeze {
                Some(part) => (cap, cap + (text as f32 * part) as i32 + 11),
                None => (cap, cap + text.max(24) + 18),
            };
        };
        let letters = if label == "Fast-forward" {
            4
        } else {
            label.len() as i32
        };
        let w = (cap + (12 * letters + 17).clamp(45, 154)).min(limit.max(cap + 34));
        (cap, w)
    }

    /// How wide `every_key` sets these, with those that share a label as one.
    pub(super) fn shown_width(&self, keys: &[Action]) -> i32 {
        let widths = keys.iter().enumerate().filter_map(|(i, a)| {
            let first = !keys[..i].iter().any(|b| b.1 == a.1);
            let pair = keys[i + 1..].iter().find(|b| b.1 == a.1).map(|b| b.0);
            first.then(|| self.key_size(a.0, a.1, pair, None).1 + 4)
        });
        widths.sum()
    }

    /// How wide a row of different keys is.
    pub(super) fn keys_width(&self, keys: &[Action]) -> i32 {
        let widths = keys
            .iter()
            .map(|a| self.key_size(a.0, a.1, None, None).1 + 4);
        widths.sum::<i32>() - 4
    }

    fn keycap(
        &mut self,
        right: i32,
        y: i32,
        key: Pad,
        label: &str,
        paired: Option<Pad>,
        clickable: bool,
        limit: Option<i32>,
    ) -> i32 {
        let pair;
        let (cap, w) = self.key_size(key, label, paired, limit);
        let mut legend = self.key(key);
        if let Some(second) = paired {
            pair = format!("{legend}/{}", self.key(second));
            legend = &pair;
        }
        let label = if label == "Fast-forward" {
            "FFWD"
        } else {
            label
        };
        let x = right - w;
        // The scene is behind these, so they bring the gray along.
        self.key_frame([x, y, w, 40], true);
        self.key_badge([x + 6, y + 6, cap - 4, 28], key, legend, paired.is_some());
        self.iv_narrow([x + cap + 6, y + 7, w - cap - 12, 26], 0x121212, label);
        if clickable {
            if let Some(second) = paired {
                self.hits.push(([x, y, w / 2, 40], Intent::Key(key)));
                self.hits
                    .push(([x + w / 2, y, w - w / 2, 40], Intent::Key(second)));
            } else {
                self.hits.push(([x, y, w, 40], Intent::Key(key)));
            }
        }
        x - 4
    }

    /// The row between two sides, and how it is at this height.
    fn framed_keys(&mut self, keys: &[Action], sides: [i32; 2], y: i32, slots: Slots) {
        if keys.is_empty() {
            return;
        }
        let mut slots = slots;
        let mut places: Vec<_> = keys.iter().map(|key| slots.place(key)).collect();
        // None may hide another, though the game has no such row.
        if (1..places.len()).any(|i| places[..i].contains(&places[i])) {
            slots = Slots::All;
            places = keys.iter().map(|key| slots.place(key)).collect();
        }
        let count = slots.count();
        // The slot of L, and whether those without a key show.
        let (first, empty) = match slots {
            Slots::All => (0, true),
            Slots::Battle => (-1, keys.iter().any(|key| key.0 == Pad::R)),
            Slots::Four => (0, false),
        };
        // All names are as high, by how wide the slots are.
        let [_, each] = slot_area(sides, count, [0, 1]);
        let tall = match each {
            _ if self.banded => BAND_KEY,
            ..NARROW_SLOT => 34,
            _ => 40,
        };
        // They come up one after another.
        let rise = self.key_rise;
        // From below the screen, or the height of the row if that is not
        // at its bottom.
        let way = match slots {
            // All the way below what those of a battle come up from.
            Slots::Battle => strip::HIGH + strip::FREE,
            _ if self.plated => 46,
            _ => (720 - y).max(46),
        };
        let down = |slot: i32| {
            let below = rise.map_or(0., |ticks| {
                let part = ((ticks - 2. * slot as f32) / 7.).clamp(0., 1.);
                way as f32 * (1. - part) * (1. - part)
            });
            y + below.round() as i32
        };
        self.keys_from = sides[1];
        if empty {
            let taken = |slot| places.iter().any(|[at, n]| (*at..at + n).contains(&slot));
            for slot in (first..count).filter(|slot| !taken(*slot)) {
                let [x, wide] = slot_area(sides, count, [slot, 1]);
                if x < self.keys_under {
                    continue;
                }
                self.key_frame([x, down(slot - first), wide, tall], self.plated);
                self.keys_from = self.keys_from.min(x);
            }
        }
        for (key, place) in keys.iter().zip(places) {
            let [x, wide] = slot_area(sides, count, place);
            let order = if slots == Slots::Four {
                slot_of(key.0)
            } else {
                place[0] - first
            };
            self.framed_key([x, down(order), wide, tall], key, each);
            self.keys_from = self.keys_from.min(x);
        }
    }

    /// The keys on the game's own black band, in line with the cards. They
    /// bring the grey of the backdrop along.
    pub(super) fn band_keys(&mut self, wide: i32, keys: &[Action]) {
        let [top, tall] = glass::BAND;
        self.banded = true;
        self.plated = true;
        let y = top + (tall - BAND_KEY) / 2;
        self.framed_keys(keys, [6, wide - 6], y, Slots::All);
        self.plated = false;
        self.banded = false;
    }

    /// Keys below a page of the lower screen, on its backdrop.
    pub(super) fn page_keys(&mut self, [x, y, w]: [i32; 3], keys: &[Action]) {
        let strip = tiny_skia::IntRect::from_xywh(x, y.min(674), w as u32, 46);
        let strip = strip.and_then(|b| self.panel.backdrop.clone_rect(b));
        if let Some(strip) = strip {
            crate::iv_art::blit(&mut self.canvas, &strip, [x, y, w, 46], 1.);
        }
        self.framed_keys(keys, [x, x + w - 3], y + 3, Slots::All);
    }

    /// The same on the black border of the picture. Only the keys have the
    /// grey of the backdrop there, or their dark names would not show.
    pub(super) fn border_keys(&mut self, [x, y, w]: [i32; 3], keys: &[Action], slots: Slots) {
        self.plated = true;
        self.framed_keys(keys, [x, x + w - 3], y + 1, slots);
        self.plated = false;
    }

    /// All of them below a page as wide as the screen.
    pub(super) fn wide_keys(&mut self, [x, y, w]: [i32; 3], keys: &[Action]) {
        self.framed_keys(keys, [x, x + w], y, Slots::All);
    }

    /// The keys of a list. The game takes them away for two ticks each time
    /// the cursor changes rows, and here they stay.
    pub(super) fn steady_keys(&mut self, moving: bool, keys: &[Action]) -> Vec<Action> {
        if !moving || !keys.is_empty() {
            self.steady = keys.to_vec();
        }
        self.steady_page = "";
        self.steady.clone()
    }

    /// The keys of a page where one or another is always up: on the lower
    /// screen they only change, or stay while the page is busy.
    pub(super) fn kept_keys(
        &mut self,
        page: &'static str,
        sorting: bool,
        keys: &[Action],
    ) -> Vec<Action> {
        let kept = self.steady_keys(self.steady_page == page && !sorting, keys);
        self.steady_page = page;
        kept
    }

    /// A key as on the lower screen: its dark badge and its name, in a white
    /// frame the backdrop shows through. A name that is too long is narrower,
    /// as "Zoom out" is there.
    fn framed_key(&mut self, b: Box2, &Action(key, label): &Action, slot: i32) {
        let [x, y, w, h] = b;
        let legend = self.key(key).to_owned();
        let letters = legend.chars().count() as i32;
        let round = self.key_shape(key, &legend, false) == Shape::Round;
        // The height of names and badges, the room around those, the least
        // and the most a badge takes, and a letter in it.
        let (height, high, [before, between, after], [least, most, letter]) = match slot {
            ..NARROW_SLOT => (20, 22, [4, 2, 5], [22, 32, 5]),
            ..90 => (21, 24, [5, 3, 4], [24, 42, 7]),
            90..WIDE_SLOT => (26, 28, [5, 5, 5], [28, 52, 9]),
            _ => (28, 28, [6, 12, 7], [28, 66, 10]),
        };
        let high = high.min(h - 10);
        let badge = if round {
            high
        } else {
            (letter * letters + 8).clamp(least, most)
        };
        self.key_frame(b, self.plated);
        if matches!(label, "Run Search" | "Change Skill") {
            self.key_light(b);
        }
        self.key_badge(
            [x + before, y + (h - high) / 2, badge, high],
            key,
            &legend,
            false,
        );
        let from = x + before + badge + between;
        let room = [from, x + w - after - from];
        // On the lower screen a name is in the middle of what the badge
        // leaves. With as much room as here that is far to the right.
        let middle = if slot < WIDE_SLOT {
            room[0] + room[1] / 2
        } else {
            x + w / 2
        };
        // That of the lower screen is short enough for a narrow slot.
        let label = if label == "Hide text" && slot < 90 && !self.translate {
            "MW Off"
        } else {
            label
        };
        let name = name_area(room, middle, self.name_width(label, height));
        let name = [name[0], y + (h - height) / 2, name[1], height];
        self.iv_narrow(name, 0x121212, label);
        self.hits.push((b, Intent::Key(key)));
    }

    /// How wide a name is as it is shown.
    pub(super) fn name_width(&self, label: &str, height: i32) -> Option<i32> {
        let shown = self
            .strings
            .as_ref()
            .filter(|_| self.translate)
            .map_or(label.into(), |t| t.get(crate::i18n::binding(label)));
        // With a little for the rounding of a larger canvas.
        self.iv_font.text_width(&shown, height).map(|w| w + 2)
    }

    /// The white frame around a key and its name.
    fn key_frame(&mut self, b: Box2, plated: bool) {
        if plated {
            self.rounded(b, [6.; 4], 0x565656, 255, None);
        }
        self.rounded(b, [6.; 4], 0xffffff, 92, None);
        self.rounded(b, [6.; 4], 0xffffff, 255, Some(3.));
    }

    /// The yellow of those that go on with the fusion.
    fn key_light(&mut self, [x, y, w, h]: Box2) {
        let inner = [x + 3, y + 3, w - 6, h - 6];
        self.rounded(inner, [3.; 4], 0xffee45, 255, None);
        let fade = w / 4;
        for i in 0..fade {
            let part = 150 * (fade - i) / fade;
            self.rect([x + 4 + i, y + 4, 1, h - 8], 0xff9a20, part as u8);
        }
    }

    /// The buttons of the lower screen are round, and L and R have the shape
    /// of those on its edge. A keyboard has its own.
    fn key_shape(&self, key: Pad, legend: &str, paired: bool) -> Shape {
        if paired {
            Shape::Key
        } else if self.bindings.ps_tile(legend).is_some()
            || self.gamepad.is_some() && matches!(legend, "A" | "B" | "X" | "Y")
        {
            Shape::Round
        } else if self.gamepad.is_some() && key == Pad::L {
            Shape::Left
        } else if self.gamepad.is_some() && key == Pad::R {
            Shape::Right
        } else {
            Shape::Key
        }
    }

    fn key_badge(&mut self, area @ [x, y, w, h]: Box2, key: Pad, legend: &str, paired: bool) {
        // From the top left corner, clockwise.
        let round = match self.key_shape(key, legend, paired) {
            Shape::Round => [14.; 4],
            Shape::Left => [5., 13., 1., 1.],
            Shape::Right => [13., 5., 1., 1.],
            Shape::Key => [6.; 4],
        };
        self.rounded(area, round, 0x5c5254, 255, None);
        self.rounded(area, round, 0x2e2c2e, 255, Some(2.));
        let glyph = [x + 3, y + 3, w - 6, h - 6];
        if !self.button_glyph(legend, glyph, 0xffffff, false) {
            let aside = self.iv_font.evened(legend, 22);
            self.text([x + aside, y, w, h], 0xffffff, 22., legend);
        }
    }

    /// A plate with these corners, or a line this wide along the inside of
    /// its edge.
    pub(super) fn rounded(
        &mut self,
        b: Box2,
        corners: [f32; 4],
        color: u32,
        alpha: u8,
        line: Option<f32>,
    ) {
        let (dst, grid) = self.canvas.parts();
        let [x, y, w, h] = grid.line(b).map(|v| v as f32);
        let line = line.map(|v| v * grid.zoom);
        let by = line.unwrap_or(0.) / 2.;
        let (l, t, r, b) = (x + by, y + by, x + w - by, y + h - by);
        // Two corners never take more than the side they share: past each
        // other, their curves leave a flat piece at every side of a circle.
        let [tl, tr, br, bl] = corners.map(|radius| radius * grid.zoom);
        let fit = [(w, tl + tr), (h, tr + br), (w, br + bl), (h, bl + tl)]
            .into_iter()
            .filter(|(_, both)| *both > 0.)
            .fold(1_f32, |fit, (side, both)| fit.min(side / both));
        let turns = [tl, tr, br, bl].map(|radius| (radius * fit - by).max(0.));
        let [tl, tr, br, bl] = turns;
        // From here on how far the handles are from the corner.
        let [ta, tb, ba, bb] = turns.map(|round| round * 0.448);
        let mut path = tiny_skia::PathBuilder::new();
        path.move_to(l + tl, t);
        path.line_to(r - tr, t);
        path.cubic_to(r - tb, t, r, t + tb, r, t + tr);
        path.line_to(r, b - br);
        path.cubic_to(r, b - ba, r - ba, b, r - br, b);
        path.line_to(l + bl, b);
        path.cubic_to(l + bb, b, l, b - bb, l, b - bl);
        path.line_to(l, t + tl);
        path.cubic_to(l, t + ta, l + ta, t, l + tl, t);
        path.close();
        let Some(path) = path.finish() else { return };
        let [_, r, g, b] = color.to_be_bytes();
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, b, alpha);
        let at = Transform::identity();
        if let Some(width) = line {
            let stroke = tiny_skia::Stroke {
                width,
                ..Default::default()
            };
            dst.stroke_path(&path, &paint, &stroke, at, None);
        } else {
            dst.fill_path(&path, &paint, tiny_skia::FillRule::Winding, at, None);
        }
    }

    pub(super) fn actions(&mut self, a: &[Action]) {
        // Story quest sheets fill the upper screen. Their free strip is
        // beside the tabs at the bottom, below the last line of text.
        let y = if a.iter().any(|Action(_, s)| matches!(*s, "Info" | "Note")) {
            668
        } else {
            14
        };
        let a = self.current(a);
        self.actions_at(&a, 1252, y);
    }

    /// The keys that belong to the page on show.
    pub(super) fn current(&self, a: &[Action]) -> Vec<Action> {
        // The game keeps this key a moment after its list has closed. It
        // belongs beside that list alone. So do the keys of the shop's lists.
        // The Camp menu's keys stay behind in the same way.
        let (shut, left) = (&self.popups.shut, &self.popups.left);
        let own = |a: &&Action| a.1 != "Settle" && !shut.contains(a) && !left.contains(a);
        a.iter().filter(own).cloned().collect()
    }

    fn squeezed(&self, keys: &[Action], right: i32) -> Option<f32> {
        let (mut fixed, mut text) = (0, 0);
        for (i, a) in keys.iter().enumerate() {
            let hidden = secondary(a.1) && !self.all_keys;
            if hidden || keys[..i].iter().any(|b| b.1 == a.1) {
                continue;
            }
            let pair = keys[i + 1..].iter().find(|b| b.1 == a.1).map(|b| b.0);
            let (cap, w) = self.key_size(a.0, a.1, pair, None);
            fixed += cap + 11 + 4;
            text += w - cap - 18;
        }
        let part = (right - 4 - fixed) as f32 / text.max(1) as f32;
        (part >= 0.45).then_some(part.min(1.1))
    }

    pub(super) fn actions_at(&mut self, a: &[Action], mut right: i32, y: i32) {
        let unique = a
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                (self.all_keys || !secondary(s.1)) && !a[..*i].iter().any(|k| k.1 == s.1)
            })
            .count();
        // Beside a portrait there is little room. The labels share it.
        self.squeeze = (right <= 520).then(|| self.squeezed(a, right)).flatten();
        let measured = self.squeeze.is_some() || self.all_keys && self.keys_width(a) <= right;
        let limit = (!measured).then_some(right / unique.max(1) as i32 - 4);
        for (i, Action(key, label)) in a.iter().enumerate().rev() {
            if secondary(label) && !self.all_keys {
                if self.hints.alpha != 0 && !self.secondary.contains(&a[i]) {
                    self.secondary.push(a[i].clone());
                }
                continue;
            }
            if a[..i].iter().any(|s| s.1 == *label) {
                continue;
            }
            let pair = a[i + 1..].iter().find(|s| s.1 == *label).map(|s| s.0);
            right = self.keycap(right, y, *key, label, pair, true, limit);
        }
        self.squeeze = None;
    }

    pub(super) fn draw_hints(&mut self) {
        if self.hints.fast {
            self.rect([22, 14, 102, 38], INK, 230);
            self.text([22, 14, 102, 38], LIME, 27., ">> FF");
        }
        if self.secondary.is_empty() || self.hints.alpha == 0 {
            return;
        }
        // Keep the live description underneath. Fade just this strip, never its hits.
        let lower = self.hints.clear_ticks == 3;
        let result = matches!(self.previous, View::ResultNext).then(|| self.result_hint());
        let y = result.map_or(if lower { 668 } else { 8 }, |(_, y)| y as usize);
        let [_, top, width, height] = surface::place([0, y as i32, 1280, 40], self.canvas.zoom);
        let stride = width as usize * 4;
        let range = stride * top as usize..stride * (top + height) as usize;
        let base = (!self.hints.held).then(|| self.canvas.data()[range.clone()].to_vec());
        let mut right = if let Some((x, _)) = result {
            x
        } else if lower || matches!(self.previous, View::AppAward(..)) {
            1252
        } else {
            875
        };
        let first = self.hits.len();
        for i in 0..self.secondary.len() {
            let Action(key, label) = self.secondary[i];
            right = self.keycap(
                right,
                y as i32,
                key,
                label,
                None,
                self.hints.held,
                Some(if result.is_some() { 152 } else { 250 }),
            );
        }
        self.hint_hits.extend(self.hits.drain(first..));
        if let Some(base) = base {
            let a = u32::from(self.hints.alpha);
            for (p, b) in self.canvas.data_mut()[range].iter_mut().zip(base) {
                *p = ((u32::from(*p) * a + u32::from(b) * (255 - a) + 127) / 255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_are_cut_like_those_of_the_console_and_keys_are_not() {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        let shapes = |ui: &Ui| {
            [Pad::A, Pad::Y, Pad::L, Pad::R].map(|key| ui.key_shape(key, ui.key(key), false))
        };
        assert!(shapes(&ui) == [Shape::Key; 4]);
        ui.gamepad = Some(Default::default());
        assert!(shapes(&ui) == [Shape::Round, Shape::Round, Shape::Left, Shape::Right]);
        assert!(ui.key_shape(Pad::L, "LB/RB", true) == Shape::Key);
    }

    #[test]
    fn round_buttons_are_circles_at_every_size() {
        for (zoom, side) in [(1., 22), (1., 24), (1., 28), (1.5, 22), (2., 24), (3., 22)] {
            for line in [None, Some(2.)] {
                let mut ui = Ui::new(None, 5. / 3.).unwrap();
                ui.canvas.restart(zoom);
                ui.rounded([8, 8, side, side], [14.; 4], 0xffffff, 255, line);
                let half = side as f32 * zoom / 2.;
                let mid = 8. * zoom + half;
                let edge = (64. * zoom) as u32;
                for (x, y) in (0..edge).flat_map(|y| (0..edge).map(move |x| (x, y))) {
                    let [dx, dy] = [x, y].map(|at| at as f32 + 0.5 - mid);
                    let away = dx.hypot(dy);
                    let inner = line.map_or(-1., |line| half - line * zoom);
                    let alpha = ui.canvas.pixel(x, y).unwrap().alpha();
                    if away > half + 0.8 || away < inner - 0.8 {
                        assert_eq!(alpha, 0, "{zoom} {side} {x} {y}");
                    } else if away < half - 0.8 && away > inner + 0.8 {
                        assert_eq!(alpha, 255, "{zoom} {side} {x} {y}");
                    }
                }
            }
        }
    }

    /// Where each key of a row is.
    fn row(keys: &[Action], slots: Slots) -> Vec<(Pad, Box2)> {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        ui.framed_keys(keys, [6, 514], 660, slots);
        let key = |(b, hit): &(Box2, Intent)| match hit {
            Intent::Key(key) => (*key, *b),
            _ => unreachable!(),
        };
        ui.hits.iter().map(key).collect()
    }

    #[test]
    fn no_name_or_neighbour_moves_or_resizes_a_key() {
        let full = ["Profile", "Skill", "Zoom out", "Sort", "Back", "OK"];
        let pads = [Pad::L, Pad::R, Pad::Y, Pad::X, Pad::B, Pad::A];
        let keys: Vec<_> = pads
            .into_iter()
            .zip(full)
            .map(|(p, s)| Action(p, s))
            .collect();
        for slots in [Slots::All, Slots::Battle, Slots::Four] {
            // Each alone, and the whole row next to those.
            let whole: Vec<_> = keys.chunks(1).flat_map(|key| row(key, slots)).collect();
            for mask in 1..64u32 {
                // Any of them, with other names.
                let some: Vec<_> = (0..6)
                    .filter(|i| mask >> i & 1 == 1)
                    .map(|i| Action(pads[i], ["Zoom in", "All"][i % 2]))
                    .collect();
                let both = |a: u32, b: u32| mask >> a & mask >> b & 1 == 1;
                let shared = match slots {
                    Slots::All | Slots::Battle => false,
                    Slots::Four => both(0, 1) || both(2, 3),
                };
                if shared {
                    // Never one over another.
                    let keys = row(&some, slots);
                    assert!(keys.windows(2).all(|k| k[0].1[0] + k[0].1[2] < k[1].1[0]));
                    continue;
                }
                for (key, b) in row(&some, slots) {
                    assert!(whole.contains(&(key, b)), "{key:?} {b:?}");
                }
            }
        }
        // From one side to the other, and all as wide.
        let whole = row(&keys, Slots::All);
        assert_eq!(whole[0].1[0], 6);
        assert_eq!(whole[5].1[0] + whole[5].1[2], 514);
        for pair in whole.windows(2) {
            let ([x, _, w, _], [next, _, wide, _]) = (pair[0].1, pair[1].1);
            assert_eq!(next, x + w + 4);
            assert!((w - wide).abs() <= 1);
        }
        // This one takes the place of two.
        let long = row(&[Action(Pad::X, "Change Skill")], Slots::All)[0].1;
        assert_eq!(long[0], whole[2].1[0]);
        assert_eq!(long[0] + long[2], whole[3].1[0] + whole[3].1[2]);
    }

    #[test]
    fn a_name_is_in_the_middle_unless_the_badge_is_in_its_way() {
        assert_eq!(name_area([40, 153], 100, Some(30)), [85, 30]);
        // No nearer to the badge, and never out of its key.
        assert_eq!(name_area([40, 53], 48, Some(44)), [40, 44]);
        assert_eq!(name_area([40, 20], 30, Some(90)), [40, 20]);
        assert_eq!(name_area([40, 20], 30, None), [40, 20]);
    }

    #[test]
    fn only_a_row_of_the_lower_screen_shows_slots_without_a_key() {
        for (slots, shown) in [
            (Slots::All, true),
            (Slots::Four, false),
            (Slots::Battle, false),
        ] {
            let mut ui = Ui::new(None, 5. / 3.).unwrap();
            ui.framed_keys(&[Action(Pad::A, "OK")], [6, 514], 660, slots);
            assert_eq!(ui.hits.len(), 1);
            let beside = ui.canvas.pixel(40, 680).unwrap().alpha() > 0;
            assert_eq!(beside, shown);
            // A page that has no keys yet has no row.
            let mut ui = Ui::new(None, 5. / 3.).unwrap();
            ui.framed_keys(&[], [6, 514], 660, slots);
            assert!(ui.canvas.data().iter().all(|v| *v == 0));
        }
    }

    #[test]
    fn keys_stay_while_the_cursor_changes_rows() {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        let keys = [Action(Pad::X, "Sort")];
        assert_eq!(ui.steady_keys(false, &keys), keys);
        assert_eq!(ui.steady_keys(true, &[]), keys);
        // They go when the list does.
        assert!(ui.steady_keys(false, &[]).is_empty());
        assert!(ui.steady_keys(true, &[]).is_empty());
    }

    #[test]
    fn keys_stay_while_an_item_is_used() {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        let [equip, profile] = ["Equip", "Profile"].map(|name| [Action(Pad::L, name)]);
        // Nothing comes along from the page before.
        ui.steady_keys(false, &[Action(Pad::X, "Sort")]);
        assert!(ui.kept_keys("Use item", false, &[]).is_empty());
        assert_eq!(ui.kept_keys("Use item", false, &equip), equip);
        for _ in 0..30 {
            assert_eq!(ui.kept_keys("Use item", false, &[]), equip);
        }
        assert_eq!(ui.kept_keys("Use item", false, &profile), profile);
        assert!(ui.kept_keys("Use item", true, &[]).is_empty());
        assert_eq!(ui.kept_keys("Use item", false, &equip), equip);
        assert!(ui.kept_keys("Use skill", false, &[]).is_empty());
    }

    #[test]
    fn settle_never_leaves_its_list() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let v = View::Actions(vec![Action(Pad::A, "Settle")]);
        ui.update(&v, 1, None);
        assert!(ui.layer().data().iter().all(|p| *p == 0));
        assert!(ui.hits.is_empty());
        let v = View::Actions(vec![Action(Pad::A, "Give")]);
        ui.update(&v, 2, None);
        assert_eq!(ui.hits.len(), 1);
    }
    #[test]
    fn a_shops_keys_leave_with_its_list() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let shop = View::Shop(crate::shop::Shop {
            tag: "shop_list",
            fitting: true,
            keys: vec![Action(Pad::Y, "Current"), Action(Pad::X, "Sort")],
            ..Default::default()
        });
        ui.popups.sample(&shop, 1);
        ui.update(&shop, 1, None);
        assert_eq!(ui.hits.len(), 2);
        let left =
            |a: &[(Pad, &'static str)]| View::Actions(a.iter().map(|a| Action(a.0, a.1)).collect());
        let both = left(&[(Pad::Y, "Current"), (Pad::X, "Sort")]);
        ui.popups.sample(&both, 2);
        ui.update(&both, 2, None);
        assert!(ui.hits.is_empty());
        // Elsewhere the same key stays.
        ui.popups.sample(&left(&[(Pad::A, "Give")]), 3);
        ui.update(&left(&[(Pad::X, "Sort")]), 4, None);
        assert_eq!(ui.hits.len(), 1);
    }
    #[test]
    fn release_expires_hits_before_pixels() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let v = View::Actions(vec![Action(Pad::A, "Next"), Action(Pad::R, "Hide text")]);
        for (frame, held, visible) in [
            (1, false, false),
            (2, true, true),
            (3, false, true),
            (8, true, true),
            (20, false, false),
        ] {
            ui.inspect(frame, &v, held, Pad::empty());
            ui.update(&v, frame, None);
            assert_eq!(ui.hint_hits.len(), if held { 2 } else { 0 });
            if held {
                let key = (850. / 1280., 28. / 720.);
                assert_eq!(ui.hit(key, true), Some(Intent::Key(Pad::R)));
                assert_eq!(ui.hit(key, false), None);
                ui.hits.push(([20, 10, 100, 40], Intent::Move(2)));
                assert_eq!(
                    ui.hit((40. / 1280., 30. / 720.), false),
                    Some(Intent::Move(2))
                );
            }
            assert_eq!(ui.layer().data().iter().any(|p| *p != 0), visible);
        }
    }
    #[test]
    fn moving_dialogue_hints_clear_pixels_and_clicks_together() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let v = View::Actions(vec![Action(Pad::A, "Next"), Action(Pad::R, "Hide text")]);
        let top = (850. / 1280., 28. / 720.);
        let bottom = (1230. / 1280., 688. / 720.);
        for (index, (clear, held, lower)) in [
            (false, true, false),
            (true, true, false),
            (true, true, false),
            (true, true, true),
            (true, false, true),
            (true, true, true),
            (false, true, false),
            (true, true, false),
            (true, true, false),
            (false, true, false),
        ]
        .into_iter()
        .enumerate()
        {
            let tick = index as u64 + 1;
            ui.inspect(tick, &v, held, Pad::empty());
            ui.sample_dialogue_band(clear);
            ui.update(&v, tick, None);
            for (position, painted) in [(top, !lower), (bottom, lower)] {
                assert_eq!(
                    ui.hit(position, true),
                    (held && painted).then_some(Intent::Key(Pad::R))
                );
                let y = (position.1 * 720.) as usize;
                let scan = &ui.layer().data()[1280 * 4 * y..1280 * 4 * (y + 1)];
                assert_eq!(scan.iter().any(|p| *p != 0), painted);
            }
        }
    }
    #[test]
    fn story_quest_tabs_leave_the_header_clear() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        for (i, label) in ["Info", "Note"].into_iter().enumerate() {
            let v = View::Actions(vec![
                Action(Pad::L, label),
                Action(Pad::R, label),
                Action(Pad::B, "Next"),
                Action(Pad::A, "Next"),
            ]);
            ui.update(&v, 1 + i as u64, None);
            assert_eq!(ui.hits.len(), 2);
            for (([x, y, w, h], intent), key) in ui.hits.iter().zip([Pad::L, Pad::R]) {
                assert!(*x > 500 && *y >= 660 && y + h <= 720);
                assert_eq!(*intent, Intent::Key(key));
                let at = (x + w / 2) as f32 / 1280.;
                assert_eq!(ui.hit((at, 30. / 720.), false), None);
                assert_eq!(ui.hit((at, 688. / 720.), false), Some(*intent));
            }
        }
    }
    #[test]
    fn effects_has_no_idle_button_or_residual_hit() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let v = View::Actions(vec![Action(Pad::X, "Effects")]);
        for (frame, held) in [(1, false), (2, true), (3, false)] {
            ui.inspect(frame, &v, held, Pad::empty());
            ui.update(&v, frame, Some(Default::default()));
            assert!(ui.hits.is_empty());
            assert_eq!(ui.hit((530. / 1280., 598. / 720.), held), None);
            assert_eq!(
                ui.hit((850. / 1280., 28. / 720.), held),
                held.then_some(Intent::Key(Pad::X))
            );
        }
    }

    #[test]
    fn contextual_keys_survive_with_their_own_bindings() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let v = View::Actions(vec![
            Action(Pad::L, "Brief"),
            Action(Pad::R, "Brief"),
            Action(Pad::B, "Back"),
            Action(Pad::A, "Give"),
        ]);
        ui.update(&v, 1, None);
        assert_eq!(
            ui.hits.iter().map(|x| x.1).collect::<Vec<_>>(),
            [
                Intent::Key(Pad::A),
                Intent::Key(Pad::L),
                Intent::Key(Pad::R)
            ]
        );
        ui.update(&View::ResultNext, 2, None);
        assert!(ui.hits.is_empty());
    }
}
