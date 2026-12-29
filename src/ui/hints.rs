use super::*;

const FADE: u64 = 12;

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

/// Around the name on a framed key, with its badge to the left.
const NAME_LEFT: i32 = 12;
const NAME_RIGHT: i32 = 7;
/// How high a row of names can be.
const NAME_MOST: i32 = 28;
const NAME_LEAST: i32 = 18;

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
        self.rect([x, y, w, 40], 0x050608, 231);
        self.art.sprite(
            &mut self.canvas,
            "buttonhelp",
            0,
            2,
            [x + 4, y + 5, cap, 30],
            1.,
        );
        let rect = [x + 4, y + 5, cap, 30];
        if !self.button_glyph(legend, rect, INK, false) {
            self.text(rect, INK, 23., legend);
        }
        self.text([x + cap + 5, y, w - cap - 6, 40], PAPER, 25., label);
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

    fn badge(shape: bool, letters: i32) -> i32 {
        if shape {
            28
        } else {
            (10 * letters + 8).clamp(28, 66)
        }
    }

    /// The same for every key, as the lower screen has them. One with a long
    /// legend takes what it needs from the others. Then the height of their
    /// names, the most that leaves room for each.
    fn frame_widths(
        &self,
        keys: &[(Pad, &'static str, Option<Pad>)],
        room: i32,
    ) -> (Vec<i32>, i32) {
        let count = keys.len() as i32;
        // Four are as wide as the cards.
        let even = room / count.max(4) - 4;
        let needs = |height: i32| -> Vec<i32> {
            let need = |&(key, label, pair): &(Pad, &'static str, Option<Pad>)| {
                let mut letters = self.key(key).chars().count() as i32;
                if let Some(second) = pair {
                    letters += 1 + self.key(second).chars().count() as i32;
                }
                let shape = pair.is_none() && self.bindings.ps_tile(self.key(key)).is_some();
                let name = self
                    .strings
                    .as_ref()
                    .filter(|_| self.translate)
                    .map_or(label.into(), |t| t.get(crate::i18n::binding(label)));
                let name = self
                    .iv_font
                    .text_width(&name, height)
                    .unwrap_or(name.chars().count() as i32 * height / 2);
                (Self::badge(shape, letters) + NAME_LEFT + name + NAME_RIGHT).max(44)
            };
            keys.iter().map(need).collect()
        };
        let free = room - 4 * count;
        let (height, needs) = (NAME_LEAST..=NAME_MOST)
            .rev()
            .map(|h| (h, needs(h)))
            .find(|(_, n)| n.iter().sum::<i32>() <= free)
            .unwrap_or_else(|| (NAME_LEAST, needs(NAME_LEAST)));
        let mut widths: Vec<_> = needs.iter().map(|&n| n.max(even)).collect();
        let over = widths.iter().sum::<i32>() - free;
        if over <= 0 {
            return (widths, height);
        }
        let spare: i32 = needs.iter().map(|&n| (even - n).max(0)).sum();
        for (wide, &need) in widths.iter_mut().zip(&needs) {
            *wide = if spare >= over {
                *wide - ((even - need).max(0) * over + spare - 1) / spare
            } else {
                need * free / needs.iter().sum::<i32>()
            };
        }
        (widths, height)
    }

    fn framed_keys(&mut self, a: &[Action], [left, right, y]: [i32; 3]) {
        let mut keys = Vec::new();
        for (i, Action(key, label)) in a.iter().enumerate() {
            if secondary(label) && !self.all_keys {
                if self.hints.alpha != 0 && !self.secondary.contains(&a[i]) {
                    self.secondary.push(a[i].clone());
                }
            } else if !a[..i].iter().any(|s| s.1 == *label) {
                let pair = a[i + 1..].iter().find(|s| s.1 == *label).map(|s| s.0);
                keys.push((*key, *label, pair));
            }
        }
        // Fewer keep to the right.
        let mut x = right - 1;
        let (widths, height) = self.frame_widths(&keys, right - 3 - left);
        for (i, (&(key, label, pair), wide)) in keys.iter().zip(widths).enumerate().rev() {
            x -= wide;
            // They come up one after another.
            let below = self.key_rise.map_or(0., |ticks| {
                let part = ((ticks - 2. * i as f32) / 7.).clamp(0., 1.);
                46. * (1. - part) * (1. - part)
            });
            let b = [x, y + below.round() as i32, wide, 40];
            self.framed_key(b, (key, label, pair), height);
            x -= 4;
        }
    }

    /// Keys below a page of the lower screen, on its backdrop.
    pub(super) fn page_keys(&mut self, [x, y, w]: [i32; 3], keys: &[Action]) {
        let strip = tiny_skia::IntRect::from_xywh(x, y.min(674), w as u32, 46);
        let strip = strip.and_then(|b| self.panel.backdrop.clone_rect(b));
        if let Some(strip) = strip {
            crate::iv_art::blit(&mut self.canvas, &strip, [x, y, w, 46], 1.);
        }
        self.framed = Some(x);
        self.all_keys = true;
        self.actions_at(keys, x + w - 2, y + 3);
        self.all_keys = false;
        self.framed = None;
    }

    /// The keys of a list. The game takes them away for two ticks each time
    /// the cursor changes rows, and here they stay.
    pub(super) fn steady_keys(&mut self, moving: bool, keys: &[Action]) -> Vec<Action> {
        if !moving || !keys.is_empty() {
            self.steady = keys.to_vec();
        }
        self.steady.clone()
    }

    /// A key as on the lower screen: its dark badge and its name, in a white
    /// frame the backdrop shows through.
    fn framed_key(
        &mut self,
        b: Box2,
        (key, label, paired): (Pad, &'static str, Option<Pad>),
        height: i32,
    ) {
        let [x, y, w, h] = b;
        let mut legend = self.key(key).to_owned();
        if let Some(second) = paired {
            legend = format!("{legend}/{}", self.key(second));
        }
        let letters = legend.chars().count() as i32;
        let shape = self.bindings.ps_tile(&legend).is_some();
        let badge = Self::badge(shape, letters);
        let area = [x + 6, y + 6, badge, 28];
        self.rounded(b, 6., 0xffffff, 92, None);
        self.rounded(b, 6., 0xffffff, 255, Some(3.));
        let round = if shape { 14. } else { 6. };
        self.rounded(area, round, 0x5c5254, 255, None);
        self.rounded(area, round, 0x2e2c2e, 255, Some(2.));
        let glyph = [area[0] + 3, area[1] + 3, badge - 6, 22];
        if !self.button_glyph(&legend, glyph, 0xffffff, false) {
            self.text(area, 0xffffff, 22., &legend);
        }
        let from = x + badge + NAME_LEFT;
        let name = [
            from,
            y + (h - height) / 2,
            x + w - NAME_RIGHT - from,
            height,
        ];
        self.iv_text(name, 0x121212, label, 0.5);
        match paired {
            Some(second) => {
                self.hits.push(([x, y, w / 2, h], Intent::Key(key)));
                let rest = [x + w / 2, y, w - w / 2, h];
                self.hits.push((rest, Intent::Key(second)));
            }
            None => self.hits.push((b, Intent::Key(key))),
        }
    }

    /// A rounded plate, or a line this wide along the inside of its edge.
    fn rounded(&mut self, b: Box2, radius: f32, color: u32, alpha: u8, line: Option<f32>) {
        let (dst, grid) = self.canvas.parts();
        let [x, y, w, h] = grid.line(b).map(|v| v as f32);
        let line = line.map(|v| v * grid.zoom);
        let by = line.unwrap_or(0.) / 2.;
        let (l, t, r, b) = (x + by, y + by, x + w - by, y + h - by);
        let round = (radius * grid.zoom - by).max(0.);
        let bend = round * 0.448;
        let mut path = tiny_skia::PathBuilder::new();
        path.move_to(l + round, t);
        path.line_to(r - round, t);
        path.cubic_to(r - bend, t, r, t + bend, r, t + round);
        path.line_to(r, b - round);
        path.cubic_to(r, b - bend, r - bend, b, r - round, b);
        path.line_to(l + round, b);
        path.cubic_to(l + bend, b, l, b - bend, l, b - round);
        path.line_to(l, t + round);
        path.cubic_to(l, t + bend, l + bend, t, l + round, t);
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
        if let Some(left) = self.framed {
            return self.framed_keys(a, [left, right, y]);
        }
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
    fn a_long_key_leaves_room_for_its_label() {
        let ui = Ui::new(None, 5. / 3.).unwrap();
        let keys = [
            (Pad::L, "Profile", None),
            (Pad::R, "Skill", None),
            (Pad::Y, "Zoom out", None),
            (Pad::X, "Sort", None),
            (Pad::A, "Stock", None),
        ];
        for count in 1..=5 {
            let (widths, height) = ui.frame_widths(&keys[..count], 512);
            assert!((NAME_LEAST..=NAME_MOST).contains(&height));
            assert_eq!(widths.len(), count);
            assert!(widths.iter().sum::<i32>() <= 512, "{widths:?}");
            assert!(widths.iter().all(|w| *w >= 60), "{widths:?}");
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
