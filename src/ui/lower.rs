//! The game's own lower screen, where it has something the upper one goes
//! without. Nothing of it is painted here.
use super::allot::BESIDE;
use super::*;
use zakuro_common::Screen::Bottom;

/// Its size.
const WIDE: f32 = 320.;
/// The App Points on it.
const POINTS: [f32; 4] = [62., 90., 196., 18.];

#[derive(Default)]
pub(super) struct Lower {
    shot: Option<zakuro_core::Screen>,
    source: Option<zakuro_gpu::ScreenRef>,
    fresh: bool,
}

/// The two texels a spot is between, and how far it is from the first.
fn between(at: f32, size: usize) -> (usize, usize, u32) {
    let at = (at - 0.5).clamp(0., (size - 1) as f32);
    let first = at as usize;
    let part = ((at - first as f32) * 256.) as u32;
    (first, (first + 1).min(size - 1), part)
}

fn mix(a: u32, b: u32, part: u32) -> u32 {
    const LO: u32 = 0x00ff00ff;
    let rest = 256 - part;
    let rb = ((a & LO) * rest + (b & LO) * part) >> 8 & LO;
    let ga = ((a >> 8 & LO) * rest + (b >> 8 & LO) * part) & !LO;
    rb | ga
}

impl Ui {
    pub(super) fn follow_lower(&mut self, view: &View, system: &mut zakuro_core::System) {
        if !matches!(view, View::AppAward(..)) {
            self.lower = Lower::default();
            return;
        }
        let source = system.direct_source(Bottom).map(|(source, _)| source);
        if source.is_some() && self.lower.source == source {
            return;
        }
        let mut shot = system
            .upright_screen(Bottom, false)
            .unwrap_or_else(|| system.read_screen_scaled(Bottom));
        // Not so fine that a step across it would skip any.
        let step = BESIDE[1] as f32 / POINTS[2] * self.canvas.zoom;
        while shot.1 as f32 >= 2. * WIDE * step && shot.1 >= 2 * WIDE as u32 {
            shot = cards::halve(&shot);
        }
        self.lower = Lower {
            shot: Some(shot),
            source,
            fresh: true,
        };
    }

    /// That screen in this area, where a spot in the area is one on it.
    fn paint_lower(&mut self, area: Box2, spot: impl Fn([f32; 2]) -> [f32; 2]) {
        self.lower.fresh = false;
        let Some((pixels, wide, tall)) = &self.lower.shot else {
            self.rect(area, 0, 255);
            return;
        };
        let (wide, tall) = (*wide as usize, *tall as usize);
        let from = pixels.as_chunks::<4>().0;
        let scale = wide as f32 / WIDE;
        let zoom = self.canvas.zoom;
        let [x, y, w, h] = self.canvas.place(area).map(|v| v.max(0) as usize);
        let pitch = self.canvas.width() as usize;
        let columns: Vec<_> = (0..w)
            .map(|i| between(spot([(i as f32 + 0.5) / zoom, 0.])[0] * scale, wide))
            .collect();
        let lines: Vec<_> = (0..h)
            .map(|i| between(spot([0., (i as f32 + 0.5) / zoom])[1] * scale, tall))
            .collect();
        let to = &mut self.canvas.pixels.data_mut().as_chunks_mut::<4>().0[y * pitch..];
        let band = h.div_ceil(4).max(1);
        let columns = &columns;
        std::thread::scope(|threads| {
            for (rows, lines) in to.chunks_mut(band * pitch).zip(lines.chunks(band)) {
                threads.spawn(move || {
                    for (row, &(upper, lower, down)) in rows.chunks_mut(pitch).zip(lines) {
                        let [upper, lower] =
                            [upper, lower].map(|line| &from[line * wide..][..wide]);
                        for (px, &(l, r, part)) in row[x..x + w].iter_mut().zip(columns) {
                            let [a, b] = [upper, lower].map(|line| {
                                let [l, r] = [line[l], line[r]].map(u32::from_le_bytes);
                                mix(l, r, part)
                            });
                            *px = (mix(a, b, down) | 0xff00_0000).to_le_bytes();
                        }
                    }
                });
            }
        });
    }

    /// The App Points it counts up, once they have slid in.
    pub(super) fn lower_points(&mut self) {
        let [left, top, wide, tall] = POINTS;
        self.lower.fresh = false;
        let there = self.lower.shot.as_ref().is_some_and(|(pixels, w, _)| {
            let scale = *w as f32 / WIDE;
            let [x, y] = [left + 3., top + tall / 2.].map(|v| (v * scale) as usize);
            let px = pixels.as_chunks::<4>().0[y * *w as usize + x];
            px[0] > 200 && px[2] < 60
        });
        if !there {
            return;
        }
        let [x, width] = BESIDE;
        let scale = width as f32 / wide;
        let height = (tall * scale).round() as i32;
        let h = self.viewport[1];
        let y = (720 - h) / 2 + h * 23 / 240 - height / 2;
        self.paint_lower([x, y, width, height], |[x, y]| {
            [left + x / scale, top + y / scale]
        });
    }

    /// They are small, and may come or go.
    pub(super) fn step_lower(&mut self) {
        self.hints_changed |= self.lower.fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_part_is_that_screen_and_nothing_else() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        // A color for each column and row of it.
        let pixels: Vec<u8> = (0..240u32)
            .flat_map(|y| (0..320u32).flat_map(move |x| [(x / 2) as u8, y as u8, 77, 255]))
            .collect();
        ui.lower.shot = Some((pixels.into(), 320, 240));
        ui.paint_lower([500, 40, 196, 18], |[x, y]| [62. + x, 90. + y]);
        let at = |x: u32, y: u32| ui.canvas.pixel(x, y).unwrap();
        for (x, y) in [(500, 40), (600, 50), (695, 57)] {
            let px = at(x, y);
            assert!(px.red().abs_diff(((x - 438) / 2) as u8) < 2, "{x} {y}");
            assert!(px.green().abs_diff((y + 50) as u8) < 2, "{x} {y}");
            assert_eq!((px.blue(), px.alpha()), (77, 255));
        }
        assert_eq!([at(696, 50).alpha(), at(600, 39).alpha()], [0; 2]);
    }
}
