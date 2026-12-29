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
            return (cap, cap + text.max(24) + 18);
        };
        let letters = if label == "Fast-forward" {
            4
        } else {
            label.len() as i32
        };
        let w = (cap + (12 * letters + 17).clamp(45, 154)).min(limit.max(cap + 34));
        (cap, w)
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
        if !self.bare_keys {
            self.rect([x, y, w, 40], 0x050608, 231);
        }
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

    pub(super) fn actions(&mut self, a: &[Action]) {
        // Story quest sheets fill the upper screen. Their free strip is
        // beside the tabs at the bottom, below the last line of text.
        let y = if a.iter().any(|Action(_, s)| matches!(*s, "Info" | "Note")) {
            668
        } else {
            14
        };
        // The game keeps this key a moment after its list has closed. It
        // belongs beside that list alone. So do the keys of the shop's lists.
        let shut = &self.popups.shut;
        let own = |a: &&Action| a.1 != "Settle" && !shut.contains(a);
        let a: Vec<_> = a.iter().filter(own).cloned().collect();
        self.actions_at(&a, 1252, y);
    }

    pub(super) fn actions_at(&mut self, a: &[Action], mut right: i32, y: i32) {
        let unique = a
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                (self.all_keys || !secondary(s.1)) && !a[..*i].iter().any(|k| k.1 == s.1)
            })
            .count();
        let measured = self.all_keys && self.keys_width(a) <= right;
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
