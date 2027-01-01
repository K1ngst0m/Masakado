//! The outline of whoever acts or is picked. Its light changes every other
//! tick, and the rest of a battle's page with it only now and then, so it can
//! be drawn over again on what was under it.
use super::*;

const DARK_LINE: u32 = 0x101010;
/// How wide the light of a card is, above and below it.
const EDGE: i32 = 128;
/// What the game adds to the frame of whoever acts, once an ally is picked.
const FRAME: [u16; 3] = [115, 227, 41];
/// And to the whole card of that ally, which does not change.
pub(super) const PICKED: [u8; 3] = [57, 113, 20];

/// A card with an outline.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Lit {
    pub card: Box2,
    /// Whether that is one of ours, and lies where it belongs.
    pub own: bool,
    /// Whether the light comes and goes around it.
    pub pulses: bool,
    /// Whether it is picked, and so in green.
    pub picked: bool,
    /// Whether it has the steady green frame.
    pub framed: bool,
}

impl Lit {
    /// The dark line of the card with all of that added to it.
    fn line(&self, light: f32) -> u32 {
        let light = if self.pulses {
            (255. * light).round() as u16
        } else {
            0
        };
        (0..3).fold(0, |line, i| {
            let green = if self.framed { FRAME[i] } else { 0 };
            let tint = if self.picked { u16::from(PICKED[i]) } else { 0 };
            line << 8 | u32::from((16 + light + green + tint).min(255))
        })
    }
}

pub(super) struct Halo {
    cards: Vec<Lit>,
    /// Whether a menu is up. The game has another pulse for a move.
    menu: bool,
    /// All that the outline can reach on the canvas, and the pixels of it
    /// before and after.
    area: Box2,
    under: Vec<u8>,
    lit: Vec<u8>,
    /// Where nothing was painted on it later.
    free: Vec<bool>,
}

/// Added to a pixel that is multiplied by its own opacity.
pub(super) fn add(pixel: &mut [u8], light: [u16; 3]) {
    for (c, v) in pixel.iter_mut().zip(light) {
        *c = (u16::from(*c) + v).min(255) as u8;
    }
    pixel[3] = pixel.iter().copied().max().unwrap_or(0);
}

impl Ui {
    pub(super) fn dark_line(&mut self, area: Box2) {
        self.card_line(area, DARK_LINE);
    }

    pub(super) fn halo(&mut self, cards: Vec<Lit>, menu: bool) {
        let mut ends = [1280, 720, 0, 0];
        for Lit { card, .. } in &cards {
            let [x, y, w, h] = *card;
            ends[0] = ends[0].min(x - 9).max(0);
            ends[1] = ends[1].min(y - 9).max(0);
            ends[2] = ends[2].max(x + w + 9).min(1280);
            ends[3] = ends[3].max(y + h + 9).min(720);
        }
        let [l, t, r, b] = ends;
        if l >= r || t >= b {
            return;
        }
        let area = [l, t, r - l, b - t];
        let mut halo = Halo {
            cards,
            menu,
            area,
            under: self.canvas.copy(area),
            lit: Vec::new(),
            free: Vec::new(),
        };
        self.draw_halo(&halo);
        halo.lit = self.canvas.copy(area);
        self.outline = Some(halo);
    }

    fn draw_halo(&mut self, halo: &Halo) {
        // Slow and down to nothing under a menu, quick while a move plays.
        let light = if halo.menu {
            self.pulse.menu
        } else {
            self.pulse.acting
        };
        for lit in &halo.cards {
            let [x, y, w, h] = lit.card;
            for (index, r) in [
                (75, [x - 9, y - 9, w + 18, 23]),
                (74, [x - 9, y + h - 14, w + 18, 23]),
                (76, [x - 9, y + 14, 10, h - 28]),
                (77, [x + w - 1, y + 14, 10, h - 28]),
            ] {
                if lit.pulses {
                    self.light_edge(index, r, light);
                }
            }
        }
        for lit in &halo.cards {
            let [x, y, w, h] = lit.card;
            if lit.framed {
                for edge in [
                    [x - 2, y - 2, w + 4, 2],
                    [x - 2, y + h, w + 4, 2],
                    [x - 2, y, 2, h],
                    [x + w, y, 2, h],
                ] {
                    self.add_light(edge, FRAME);
                }
            }
            // The light starts on the dark line of the card itself, all of it,
            // until that is white. The green comes right behind it.
            if lit.own {
                self.card_line(lit.card, lit.line(light));
            }
        }
    }

    /// One side of the light. Only the middle of it grows with a wider card.
    fn light_edge(&mut self, index: u16, area: Box2, light: f32) {
        let [x, y, w, h] = area;
        let mut ends = Vec::new();
        if w > 2 * EDGE {
            let under = self.canvas.copy(area);
            for (left, end) in [(x, x), (x + w - EDGE, x + w - EDGE / 2)] {
                let (own, half) = ([left, y, EDGE, h], [end, y, EDGE / 2, h]);
                self.art
                    .sprite(&mut self.canvas, "battlelow", 0, index, own, light);
                ends.push((half, self.canvas.copy(half)));
                self.canvas.put(area, &under);
            }
        }
        self.art
            .sprite(&mut self.canvas, "battlelow", 0, index, area, light);
        for (half, pixels) in ends {
            self.canvas.put(half, &pixels);
        }
    }

    /// Light on what is there, as the game puts it: added, up to white.
    fn add_light(&mut self, area: Box2, light: [u16; 3]) {
        let [x, y, w, h] = self.canvas.place(area).map(|v| v.max(0) as usize);
        let stride = 4 * self.canvas.width() as usize;
        let across = (4 * x).min(stride)..(4 * (x + w)).min(stride);
        let rows = self.canvas.data_mut().chunks_exact_mut(stride);
        for row in rows.skip(y).take(h) {
            for pixel in row[across.clone()].chunks_exact_mut(4) {
                add(pixel, light);
            }
        }
    }

    /// Whether the outline can change without the rest of the page.
    pub(super) fn halo_is_free(&mut self) -> bool {
        let Some(halo) = &mut self.outline else {
            return false;
        };
        if halo.free.is_empty() {
            let now = self.canvas.copy(halo.area);
            let same = now.chunks_exact(4).zip(halo.lit.chunks_exact(4));
            halo.free = same.map(|(now, lit)| now == lit).collect();
        }
        // The list of a menu only reaches over a side of it.
        2 * halo.free.iter().filter(|&&free| free).count() > halo.free.len()
    }

    /// Give it the light it has now. `since` is the revision before this tick,
    /// which may have had a patch already.
    pub(super) fn step_halo(&mut self, since: u64) {
        let Some(halo) = self.outline.take() else {
            return;
        };
        let before = self.canvas.copy(halo.area);
        self.canvas.put(halo.area, &halo.under);
        self.draw_halo(&halo);
        let mut now = self.canvas.copy(halo.area);
        let pixels = now.chunks_exact_mut(4).zip(before.chunks_exact(4));
        for ((now, before), free) in pixels.zip(&halo.free) {
            if !free {
                now.copy_from_slice(before);
            }
        }
        self.canvas.put(halo.area, &now);
        self.patched(halo.area, since);
        self.outline = Some(halo);
    }

    /// This part has changed, with whatever else did since that revision.
    pub(super) fn patched(&mut self, area: Box2, since: u64) {
        let [x, y, w, h] = self.canvas.place(area).map(|v| v.max(0) as u32);
        let mut patch = [x, y, x + w, y + h];
        if self.revision == since {
            self.revision += 1;
        } else if let Some([[l, t, r, b]]) = self.damage {
            let [x, y, right, end] = patch;
            patch = [x.min(l), y.min(t), right.max(r), end.max(b)];
        } else {
            // All of it goes on anyway.
            return;
        }
        self.damage = Some([patch]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MENU: Lit = Lit {
        card: [40, 60, 110, 169],
        own: true,
        pulses: true,
        picked: false,
        framed: false,
    };

    #[test]
    fn the_line_gets_all_the_light_that_the_game_adds() {
        // As read from a fight: dark, on the way up, and at the top of the
        // slow pulse and of the quick one.
        for (light, value) in [(0., 16), (0.4, 118), (0.8, 220), (0.95, 255), (1., 255)] {
            assert_eq!(MENU.line(light), value * 0x010101);
        }
    }

    #[test]
    fn a_picked_ally_glows_and_whoever_acts_has_a_steady_frame() {
        // As read from a fight, with the light down and up. The game has five
        // or six bits for each color.
        let near = |line: u32, [r, g, b]: [i32; 3]| {
            let [_, x, y, z] = line.to_be_bytes().map(i32::from);
            [(x, r), (y, g), (z, b)]
                .iter()
                .all(|(a, b)| (a - b).abs() <= 9)
        };
        let picked = Lit {
            picked: true,
            ..MENU
        };
        assert!(near(picked.line(0.), [74, 130, 33]));
        assert!(near(picked.line(0.29), [148, 207, 115]));
        assert!(near(picked.line(0.8), [255, 255, 247]));
        let acts = Lit {
            pulses: false,
            framed: true,
            ..MENU
        };
        assert!(near(acts.line(0.), [132, 243, 57]));
        assert_eq!(acts.line(0.), acts.line(0.8));
        // Someone can pick themselves.
        let both = Lit {
            framed: true,
            ..picked
        };
        assert!(near(both.line(0.), [189, 255, 74]));

        let mut pixel = [60, 60, 60, 90];
        add(&mut pixel, FRAME);
        assert_eq!(pixel, [175, 255, 101, 255]);
    }

    #[test]
    fn a_pulse_looks_the_same_without_painting_the_rest() {
        for zoom in [1., 2.] {
            let paint = |light: f32| {
                let mut ui = Ui::new(None, 16. / 9.).unwrap();
                ui.canvas.restart(zoom);
                ui.rect([0, 0, 400, 400], 0x334455, 200);
                ui.pulse.menu = light;
                ui.halo(vec![MENU], true);
                // A row of the list lies over a part of it.
                ui.rect([143, 100, 200, 20], 0, 255);
                ui
            };
            let mut ui = paint(0.);
            for light in [0.04, 0.4, 0.8, 0.78, 0.] {
                ui.pulse.menu = light;
                assert!(ui.halo_is_free());
                let since = ui.revision;
                ui.step_halo(since);
                assert_eq!(ui.revision, since + 1);
                let whole = paint(light);
                assert!(ui.canvas.data() == whole.canvas.data(), "{zoom} {light}");
            }
            // The chosen command had its own patch in the same tick.
            ui.clear_patch([700, 500, 800, 600]);
            let since = ui.revision;
            ui.step_halo(since - 1);
            let k = zoom as u32;
            assert_eq!(ui.revision, since);
            assert_eq!(ui.damage, Some([[31 * k, 51 * k, 800 * k, 600 * k]]));
            // With most of it covered, the page is painted again.
            let mut ui = paint(0.5);
            ui.rect([0, 0, 400, 400], 0, 128);
            assert!(!ui.halo_is_free());
        }
    }
}
