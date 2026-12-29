//! The bottom screen's moving lines and drifting dots, drawn by us under our
//! own see-through cards, as the lowest layer.
//! Paths are measured from a recording of that screen. The normal setting
//! moves them a little slower than it, to be easier on the eyes.
use crate::settings::{CRT_NORMAL, CRT_SPEEDS};

type Box2 = [i32; 4];

/// Where the effects show this paint, in canvas pixels.
pub(super) struct Crt {
    pub cards: Vec<Box2>,
    /// How fast everything moves, against the original's 1.
    pub pace: f32,
}

impl Default for Crt {
    fn default() -> Self {
        Self {
            cards: Vec::new(),
            pace: CRT_SPEEDS[CRT_NORMAL].1,
        }
    }
}

// Canvas pixels for each of the guest's.
const SCALE: f32 = 110. / 77.;

// Each line's speed in guest rows a tick, its start and its strength.
const LINES: [(f32, f32, u8); 8] = [
    (0.32, 20., 30),
    (0.46, 170., 38),
    (0.67, 300., 26),
    (0.77, 95., 34),
    (0.97, 410., 22),
    (1.27, 250., 28),
    (2.1, 60., 10),
    (2.8, 355., 8),
];

// Each dot's start and its movement a tick, in guest pixels.
const DOTS: [[f32; 4]; 9] = [
    [20., 30., 1.77, -0.92],
    [200., 180., -1.46, 0.91],
    [230., 100., -1.67, -0.52],
    [110., 220., -1.22, -0.24],
    [50., 40., 2.38, -0.14],
    [140., 150., 0.33, -0.05],
    [40., 190., 0.95, -1.1],
    [235., 55., -1.66, -0.3],
    [100., 75., 2.6, 0.96],
];

// How much of each strength is drawn, before the see-through card covers it.
const LINE_GAIN: f32 = 3.;
const DOT_GAIN: f32 = 1.5;

// Back and forth between 0 and `span`.
fn bounce(at: f32, span: f32) -> f32 {
    let p = at.rem_euclid(2. * span);
    if p > span {
        2. * span - p
    } else {
        p
    }
}

impl Crt {
    pub fn clear(&mut self) {
        self.cards.clear();
    }

    /// The same all over a page: the lower screen's 320 by 240 on its size.
    pub fn across(&self, [w, h]: [u32; 2], tick: u64) -> Vec<([f32; 4], u8)> {
        let t = (tick % 1_000_000) as f32 * self.pace;
        let [w, h] = [w as f32, h as f32];
        let scale = h / 240.;
        let mut out = Vec::new();
        for (speed, start, alpha) in LINES {
            let row = bounce(start + speed * t, 239.);
            out.push(([0., row * scale, w, scale], alpha + alpha / 2));
        }
        for [x0, y0, dx, dy] in DOTS {
            let cx = bounce(x0 + dx * t, 319.) * w / 320.;
            let cy = bounce(y0 + dy * t, 239.) * scale;
            for (half, alpha) in [(2.5 * scale, 100), (1.5 * scale, 190)] {
                out.push(([cx - half, cy - half, 2. * half, 2. * half], alpha));
            }
        }
        out
    }

    /// White rectangles to blend under the HUD at `tick`: left, top, width and
    /// height in canvas pixels, then opacity.
    pub fn rects(&self, tick: u64) -> Vec<([f32; 4], u8)> {
        let mut out = Vec::new();
        // Long enough to repeat rarely, short enough to stay exact as f32.
        let t = (tick % 1_000_000) as f32 * self.pace;
        for &[x, y, w, h] in &self.cards {
            // Guest row 41 is the top of a face, 56 rows down our card.
            let zero = (y + 56) as f32 - 41. * SCALE;
            // Guest column 3 is the first card's left edge.
            let origin = 24. - 3. * SCALE;
            let [left, right] = [(x + 2) as f32, (x + w - 2) as f32];
            let [top, bottom] = [(y + 2) as f32, (y + h - 2) as f32];
            let mut add = |[l, t, r, b]: [f32; 4], alpha: f32| {
                let [l, t, r, b] = [l.max(left), t.max(top), r.min(right), b.min(bottom)];
                if r > l && b > t {
                    // Only a part of this shows through a card.
                    out.push(([l, t, r - l, b - t], alpha as u8));
                }
            };
            for (speed, start, alpha) in LINES {
                // Between rows too, so a line glides instead of stepping.
                let row = bounce(start + speed * t, 239.);
                let at = zero + row * SCALE;
                add([left, at, right, at + SCALE], f32::from(alpha) * LINE_GAIN);
            }
            for [x0, y0, dx, dy] in DOTS {
                let cx = origin + bounce(x0 + dx * t, 319.) * SCALE;
                let cy = zero + bounce(y0 + dy * t, 239.) * SCALE;
                for (half, alpha) in [(2.5 * SCALE, 60.), (1.5 * SCALE, 120.)] {
                    add(
                        [cx - half, cy - half, cx + half, cy + half],
                        alpha * DOT_GAIN,
                    );
                }
            }
        }
        out
    }
}
