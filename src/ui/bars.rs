//! The level, gauges, affinities and attributes beside a portrait. The game
//! lays them out for its own screen. Made to fit above a sheet, they would be
//! squeezed into the pixels of the scene, so they are taken out of it here and
//! painted on the canvas, at the window's own resolution.
use super::*;
use crate::iv_art::SheetImage;
use std::cell::RefCell;
use zakuro_gpu::shader::Vec4;

/// The sheets the pieces are cut from, and the size of their grids.
pub(crate) const SHEETS: [(&str, u16); 4] = [
    ("status", 0),
    ("NUMBERFONT", 0),
    ("NUMBERFONT", 3),
    ("NUMBERFONT", 1),
];
/// What the game draws is on its screen this many frames later.
const LAG: u64 = 3;
/// Ticks they take to go, when nobody is chosen any more.
const GOING: u64 = 10;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Piece {
    /// Left, top, right and bottom on the canvas.
    pub area: [f32; 4],
    /// The sheet, and the part of it in its own texels. None is plain color.
    pub from: Option<(usize, [f32; 4])>,
    /// Of each corner: top left, top right, bottom left, bottom right.
    pub colors: [Vec4; 4],
    /// Whether it lights what is behind it instead of covering it.
    pub adds: bool,
}

/// Where the page beside a portrait begins.
const PAGE: f32 = 216.;

impl Piece {
    /// What of it is outside a page that ends at `edge`. That one is of glass,
    /// and this would show between the cards.
    fn beside(&self, edge: f32) -> impl Iterator<Item = Self> {
        let [l, t, r, b] = self.area;
        [[l, t, r, b.min(PAGE)], [l.max(edge), t.max(PAGE), r, b]]
            .map(|part| self.cut(part))
            .into_iter()
            .flatten()
    }

    fn cut(&self, part: [f32; 4]) -> Option<Self> {
        if part[2] <= part[0] || part[3] <= part[1] {
            return None;
        }
        let [l, t, r, b] = self.area;
        let u = |x: f32| (x - l) / (r - l);
        let v = |y: f32| (y - t) / (b - t);
        let mix = |a: f32, b: f32, part: f32| a + (b - a) * part;
        let tint = |x: f32, y: f32| {
            std::array::from_fn(|c| {
                let [a, b, d, e] = self.colors.map(|color| color[c]);
                mix(mix(a, b, u(x)), mix(d, e, u(x)), v(y))
            })
        };
        let [x, y, right, end] = part;
        Some(Self {
            area: part,
            from: self.from.map(|(sheet, [l, t, r, b])| {
                let from = [
                    mix(l, r, u(x)),
                    mix(t, b, v(y)),
                    mix(l, r, u(right)),
                    mix(t, b, v(end)),
                ];
                (sheet, from)
            }),
            colors: [tint(x, y), tint(right, y), tint(x, end), tint(right, end)],
            adds: self.adds,
        })
    }

    /// The dark cell a change is shown in, while there is none.
    fn is_empty_cell(&self, all: &[Self]) -> bool {
        // Its left side is cut while it slides in.
        let Some((0, [_, _, edge, end])) = self.from else {
            return false;
        };
        if !matches!([edge, end].map(f32::round), [44., 35.] | [22., 116.]) {
            return false;
        }
        let [l, t, r, b] = self.area;
        !all.iter().any(|p| {
            let [x, y] = [(p.area[0] + p.area[2]) / 2., (p.area[1] + p.area[3]) / 2.];
            // A new level has its changes in the digits of the stats.
            matches!(p.from, Some((1..=3, _))) && (l..r).contains(&x) && (t..b).contains(&y)
        })
    }
}

#[derive(Default)]
struct Watch {
    on: bool,
    /// Whether the game has drawn its upper screen in this frame.
    drawn: bool,
    pieces: Vec<Piece>,
}

// Immediate draws run synchronously on the guest thread.
thread_local! {
    static WATCH: RefCell<Watch> = RefCell::default();
}

/// Call it for everything the game draws on its upper screen.
pub(crate) fn drawn() {
    WATCH.with_borrow_mut(|w| w.drawn = true);
}

/// Whether the canvas takes this one over. The scene is to go without it then.
pub(crate) fn take(piece: impl FnOnce() -> Option<Piece>) -> bool {
    WATCH.with_borrow_mut(|w| {
        let piece = w.on.then(piece).flatten();
        let taken = piece.is_some();
        w.pieces.extend(piece);
        taken
    })
}

/// Whether the last picture of the game has any.
pub(crate) fn shown() -> bool {
    WATCH.with_borrow(|w| !w.pieces.is_empty() || (w.on && !w.drawn))
}

/// The sheet a texture of this size is, for a cell this wide.
pub(crate) fn sheet_of(dim: u32, wide: f32) -> Option<usize> {
    match dim {
        0x0100_0100 => Some(0),
        // The level has digits of its own.
        0x0040_0020 => Some(if wide == 8. { 2 } else { 1 }),
        // So does the change a piece of gear would make.
        0x0040_0040 => Some(3),
        _ => None,
    }
}

impl Ui {
    /// Before each frame of the game.
    pub(crate) fn watch_bars(&mut self, view: &View) {
        self.step_allot(view);
        self.step_dismissal(view);
        let page = match view {
            View::Shop(v) => v.fitting || v.equipment,
            View::Lesson(_) => scene::growth_sheet(view),
            // On its way out it still has them.
            View::RosterExit { sheet, .. } => sheet.plain(),
            _ => scene::sheet(view),
        };
        let framed = match view {
            View::Shop(v) => v.equipment,
            View::RosterExit { .. } => true,
            _ => scene::sheet(view),
        };
        crate::projection::frame(framed.then_some(self.viewport[1]));
        let on = page && self.art.has_bars();
        WATCH.with_borrow_mut(|w| {
            w.on = on;
            w.drawn = false;
            w.pieces.clear();
        });
    }

    /// After it. Whether other ones are on the screen now.
    pub(super) fn sample_bars(&mut self, frame: u64) -> bool {
        WATCH.with_borrow_mut(|w| {
            let last = self.bars_due.back();
            let last = last.map_or(&self.bars, |due| &due.1);
            // Not every frame of the game draws. One that does by itself
            // again may come late, and twice is better than not at all.
            let lag = LAG + u64::from(!w.on);
            if (!w.on || w.drawn) && &w.pieces != last {
                let pieces = std::mem::take(&mut w.pieces);
                self.bars_due.push_back((frame + lag, pieces));
            }
        });
        let mut changed = false;
        while self.bars_due.front().is_some_and(|due| due.0 <= frame) {
            let (_, next) = self.bars_due.pop_front().unwrap();
            let last = std::mem::replace(&mut self.bars, next);
            let fades = self.bars.is_empty() && !last.is_empty();
            self.bars_gone = fades.then_some((frame, last));
            changed = true;
        }
        if let Some((since, _)) = self.bars_gone {
            self.bars_left = 1. - (frame - since) as f32 / GOING as f32;
            if self.bars_left <= 0. || !WATCH.with_borrow(|w| w.on) {
                self.bars_gone = None;
            }
            changed = true;
        }
        changed
    }

    /// Behind all that is on the canvas, where the scene is. The last one
    /// goes first, as the others are behind it.
    pub(super) fn draw_bars(&mut self) {
        let zoom = self.canvas.zoom;
        let page = self.stock_edge();
        let spare = match &self.previous {
            View::Shop(v) => v.equipment,
            View::Lesson(_) | View::Mido(_) | View::Book(_) => true,
            _ => false,
        };
        let (bars, left) = match &self.bars_gone {
            Some((_, gone)) => (gone, self.bars_left),
            None => (&self.bars, 1.),
        };
        let clear: Vec<_>;
        let bars = if let Some(edge) = page {
            clear = bars.iter().flat_map(|p| p.beside(edge)).collect();
            &clear
        } else {
            bars
        };
        // What only lights the others goes over all of them.
        let (lights, solid): (Vec<_>, Vec<_>) = bars.iter().rev().partition(|p| p.adds);
        for piece in solid.into_iter().chain(lights) {
            if spare && piece.is_empty_cell(bars) {
                continue;
            }
            let mut colors = piece.colors;
            colors.iter_mut().for_each(|c| c[3] *= left);
            let mut area = piece.area.map(|v| v * zoom);
            let from = match piece.from {
                Some((sheet, part)) => {
                    let Some(image) = self.art.bars(sheet) else {
                        continue;
                    };
                    // Plates have straight edges. Digits stay evenly apart.
                    if sheet == 0 {
                        area = area.map(f32::round);
                    }
                    Some((image, part))
                }
                None => None,
            };
            paint(&mut self.canvas.pixels, from, area, &colors, piece.adds);
        }
    }
}

/// For each pixel from the first on: how much of it is covered, and the texels
/// it takes with their weights. None of them lies outside of the part.
struct Line {
    first: usize,
    cells: Vec<(f32, usize, Vec<f32>)>,
}

fn line([start, end]: [f32; 2], part: Option<[f32; 2]>, size: usize) -> Line {
    let first = start.max(0.).floor() as usize;
    let last = (end.max(0.).ceil() as usize).min(size);
    let cells = (first..last).map(|i| {
        let (l, r) = ((i as f32).max(start), (i as f32 + 1.).min(end));
        let Some([from, to]) = part else {
            return ((r - l).max(0.), 0, Vec::new());
        };
        let step = (to - from) / (end - start);
        let (a, b) = (from + (l - start) * step, from + (r - start) * step);
        // At least a texel wide, so that a larger one comes out smooth.
        let half = ((b - a) / 2.).max(0.5);
        let mid = (a + b) / 2.;
        let (a, b) = ((mid - half).max(from), (mid + half).min(to));
        let texel = a.floor() as usize;
        let ends = (b.ceil() as usize).max(texel + 1);
        let weights = (texel..ends).map(|t| (b.min(t as f32 + 1.) - a.max(t as f32)).max(0.));
        let mut weights: Vec<f32> = weights.collect();
        let sum: f32 = weights.iter().sum();
        weights.iter_mut().for_each(|w| *w /= sum.max(1e-6));
        ((r - l).max(0.), texel, weights)
    });
    Line {
        first,
        cells: cells.collect(),
    }
}

fn paint(
    dst: &mut Pixmap,
    from: Option<(&SheetImage, [f32; 4])>,
    [l, t, r, b]: [f32; 4],
    colors: &[Vec4; 4],
    adds: bool,
) {
    if r <= l || b <= t {
        return;
    }
    let (width, height) = (dst.width() as usize, dst.height() as usize);
    let part = from.map(|(image, part)| part.map(|v| v * image.scale as f32));
    let across = line([l, r], part.map(|p| [p[0], p[2]]), width);
    let down = line([t, b], part.map(|p| [p[1], p[3]]), height);
    let out = dst.pixels_mut();
    let mut row = vec![[0f32; 4]; across.cells.len()];
    for (j, (tall, top, rows)) in down.cells.iter().enumerate() {
        row.fill([255.; 4]);
        if let Some((image, _)) = from {
            row.fill([0.; 4]);
            let wide = image.pixels.width() as usize;
            let texels = image.pixels.pixels();
            for (k, weight) in rows.iter().enumerate() {
                let Some(source) = texels.get((top + k) * wide..(top + k + 1) * wide) else {
                    continue;
                };
                for ((_, left, columns), sum) in across.cells.iter().zip(&mut row) {
                    for (p, part) in source[(*left).min(wide)..].iter().zip(columns) {
                        let by = weight * part;
                        for (s, v) in sum
                            .iter_mut()
                            .zip([p.red(), p.green(), p.blue(), p.alpha()])
                        {
                            *s += by * f32::from(v);
                        }
                    }
                }
            }
        }
        let y = down.first + j;
        let v = ((y as f32 + 0.5 - t) / (b - t)).clamp(0., 1.);
        for (i, ((covered, ..), texel)) in across.cells.iter().zip(&row).enumerate() {
            let x = across.first + i;
            let u = ((x as f32 + 0.5 - l) / (r - l)).clamp(0., 1.);
            let tint: [f32; 4] = std::array::from_fn(|c| {
                let side = |a: usize| colors[a][c] * (1. - u) + colors[a + 1][c] * u;
                (side(0) * (1. - v) + side(2) * v).clamp(0., 1.)
            });
            let part = covered * tall * tint[3];
            let alpha = texel[3] * part;
            if alpha <= 0. {
                continue;
            }
            let pixel = &mut out[y * width + x];
            let over = [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()];
            let under = [
                texel[0] * tint[0] * part,
                texel[1] * tint[1] * part,
                texel[2] * tint[2] * part,
                alpha,
            ];
            let rest = 1. - f32::from(over[3]) / 255.;
            let (rest, under) = if adds {
                (1., [under[0], under[1], under[2], 0.])
            } else {
                (rest, under)
            };
            let [r, g, b, a] =
                std::array::from_fn(|c| (f32::from(over[c]) + under[c] * rest + 0.5) as u8);
            if let Some(p) =
                tiny_skia::PremultipliedColorU8::from_rgba(r.min(a), g.min(a), b.min(a), a)
            {
                *pixel = p;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: [Vec4; 4] = [[1.; 4]; 4];

    /// White from texel 4 to 12, red right behind it.
    fn sheet() -> SheetImage {
        let mut pixels = Pixmap::new(16, 8).unwrap();
        for (i, p) in pixels.pixels_mut().iter_mut().enumerate() {
            let [r, g, b, a] = match i % 16 {
                4..12 => [255; 4],
                12.. => [255, 0, 0, 255],
                _ => [0; 4],
            };
            *p = tiny_skia::PremultipliedColorU8::from_rgba(r, g, b, a).unwrap();
        }
        SheetImage { pixels, scale: 4 }
    }

    #[test]
    fn nothing_beside_the_part_shows_at_any_size() {
        let sheet = sheet();
        for wide in [1.5, 3.1, 7.4, 8., 21.7, 40.] {
            let mut out = Pixmap::new(48, 12).unwrap();
            let area = [2.3, 1., 2.3 + wide, 9.];
            paint(
                &mut out,
                Some((&sheet, [1., 0., 3., 2.])),
                area,
                &WHITE,
                false,
            );
            let mut sum = 0.;
            for p in out.pixels() {
                assert_eq!([p.red(), p.green()], [p.blue(), p.alpha()], "{wide}");
                sum += f32::from(p.alpha()) / 255.;
            }
            assert!((sum - 8. * wide).abs() < 1., "{wide} {sum}");
        }
    }

    #[test]
    fn a_page_of_glass_hides_what_is_behind_it() {
        let ramp = [[0., 0., 0., 1.], [1.; 4], [0., 0., 0., 1.], [1.; 4]];
        let piece = Piece {
            area: [100., 206., 300., 226.],
            from: Some((0, [0., 0., 100., 10.])),
            colors: ramp,
            adds: false,
        };
        let parts: Vec<_> = piece.beside(200.).collect();
        assert_eq!(parts[0].area, [100., 206., 300., 216.]);
        assert_eq!(parts[0].from, Some((0, [0., 0., 100., 5.])));
        assert_eq!(parts[1].area, [200., 216., 300., 226.]);
        assert_eq!(parts[1].from, Some((0, [50., 5., 100., 10.])));
        assert_eq!(parts[1].colors.map(|c| c[0]), [0.5, 1., 0.5, 1.]);
        // One above the page stays as it is.
        let above = Piece {
            area: [0., 100., 50., 120.],
            ..piece
        };
        assert_eq!(above.beside(520.).collect::<Vec<_>>(), [above.clone()]);
    }

    #[test]
    fn plain_color_runs_from_corner_to_corner() {
        let mut out = Pixmap::new(20, 4).unwrap();
        let [dark, light] = [[0.2, 0.2, 0., 1.], [0.8, 0.8, 0., 1.]];
        let colors = [dark, light, dark, light];
        paint(&mut out, None, [0., 0., 20., 4.], &colors, false);
        let red = |x| out.pixel(x, 2).unwrap().red();
        assert!((0..19).all(|x| red(x) < red(x + 1)));
        assert_eq!(out.pixel(9, 1).unwrap().alpha(), 255);
        // Past the edges there is nothing to paint on.
        out.fill(tiny_skia::Color::TRANSPARENT);
        paint(&mut out, None, [-9., -3., 40., 9.], &WHITE, false);
        paint(&mut out, None, [30., 9., 40., 12.], &WHITE, false);
        assert_eq!(out.pixel(19, 3).unwrap().red(), 255);
    }

    #[test]
    fn a_cell_without_a_change_is_left_out() {
        let piece = |area, from| Piece {
            area,
            from: Some(from),
            colors: WHITE,
            adds: false,
        };
        let cell = [600., 120., 640., 140.];
        let full = piece(cell, (0, [9., 21., 44., 35.]));
        let cut = piece(cell, (0, [30., 21., 44., 35.]));
        let row = piece([300., 120., 640., 140.], (0, [8., 35., 210., 52.]));
        let digit = piece([620., 124., 628., 136.], (3, [0., 0., 7., 12.]));
        let other = piece([620., 154., 628., 166.], (3, [0., 0., 7., 12.]));
        for cell in [&full, &cut] {
            assert!(cell.is_empty_cell(&[cell.clone(), row.clone(), other.clone()]));
            assert!(!cell.is_empty_cell(&[cell.clone(), digit.clone()]));
        }
        assert!(!row.is_empty_cell(&[row.clone()]));
    }

    #[test]
    fn a_popup_stays_in_front() {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        let piece = |x: f32, red: f32| Piece {
            area: [x, 100., x + 40., 110.],
            from: None,
            colors: [[red, 0., 0., 1.]; 4],
            adds: false,
        };
        ui.bars = vec![piece(10., 0.5), piece(30., 1.)];
        ui.canvas.pixels.fill(tiny_skia::Color::TRANSPARENT);
        ui.rect([60, 90, 40, 40], 0x0000ff, 255);
        ui.draw_bars();
        let at = |x| {
            let p = ui.canvas.pixels.pixel(x, 105).unwrap();
            [p.red(), p.blue()]
        };
        // The second one lies on the first, and the popup on both.
        assert_eq!([at(20), at(40), at(65)], [[128, 0], [255, 0], [0, 255]]);
    }

    #[test]
    fn a_blink_lights_the_gauge_and_nothing_else() {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        let piece = |area, adds, color| Piece {
            area,
            from: None,
            colors: [color; 4],
            adds,
        };
        // In the order of the game: the gauge and its blink, which has nothing behind its right half.
        ui.bars = vec![
            piece([10., 100., 40., 110.], false, [0.5, 0.25, 0., 1.]),
            piece([30., 100., 60., 110.], true, [1., 0.4, 0., 0.5]),
        ];
        ui.canvas.pixels.fill(tiny_skia::Color::TRANSPARENT);
        ui.draw_bars();
        let at = |x| {
            let p = ui.canvas.pixels.pixel(x, 105).unwrap();
            [p.red(), p.green(), p.blue(), p.alpha()]
        };
        assert_eq!(at(20), [128, 64, 0, 255]);
        assert_eq!(at(35), [255, 115, 0, 255]);
        assert_eq!(at(50), [0; 4]);
    }

    #[test]
    fn pieces_stay_while_the_game_draws_nothing() {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        let piece = Piece {
            area: [10., 100., 40., 110.],
            from: None,
            colors: WHITE,
            adds: false,
        };
        let mut now = 0;
        let mut frame = |ui: &mut Ui, on, seen, pieces: usize| {
            WATCH.set(Watch {
                on,
                ..Default::default()
            });
            if seen {
                drawn();
            }
            for _ in 0..pieces {
                take(|| Some(piece.clone()));
            }
            // Nothing shows before the picture it belongs to.
            let before = ui.bars.len();
            let going = ui.bars_gone.is_some();
            let first = ui.sample_bars(now);
            assert!(first == going && ui.bars.len() == before);
            now += LAG + u64::from(!on);
            WATCH.set(Watch {
                on: true,
                ..Default::default()
            });
            let shown = (ui.sample_bars(now), ui.bars.len());
            now += 1;
            shown
        };
        assert_eq!(frame(&mut ui, true, true, 1), (true, 1));
        assert_eq!(frame(&mut ui, true, true, 1), (false, 1));
        assert_eq!(frame(&mut ui, true, false, 0), (false, 1));
        assert_eq!(frame(&mut ui, true, true, 2), (true, 2));
        assert_eq!(frame(&mut ui, true, true, 0), (true, 0));
        assert!(ui.bars_gone.is_some() && ui.bars_left == 1.);
        assert_eq!(frame(&mut ui, true, true, 1), (true, 1));
        assert!(ui.bars_gone.is_none());
        // On another page they are the game's own again.
        assert_eq!(frame(&mut ui, false, true, 1), (true, 0));
    }

    #[test]
    fn the_last_pieces_fade_when_nobody_is_chosen() {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        let piece = Piece {
            area: [10., 100., 40., 110.],
            from: None,
            colors: WHITE,
            adds: false,
        };
        ui.bars_gone = Some((7, vec![piece]));
        let mut last = 255;
        for tick in 7..=7 + GOING {
            WATCH.set(Watch {
                on: true,
                ..Default::default()
            });
            assert!(ui.sample_bars(tick));
            ui.canvas.pixels.fill(tiny_skia::Color::TRANSPARENT);
            ui.draw_bars();
            let now = ui.canvas.pixels.pixel(20, 105).unwrap().alpha();
            assert!(now <= last && last - now < 30);
            last = now;
        }
        assert_eq!(last, 0);
        assert!(ui.bars_gone.is_none());
    }
}
