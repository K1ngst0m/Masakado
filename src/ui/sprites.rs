//! Lays the guest's own effect sprites over our cards, at our resolution.
use zakuro_gpu::Sprite;

/// A sprite put in the pixels of the canvas.
pub(super) struct Placed<'a> {
    pub sprite: &'a Sprite,
    pub corners: [[f32; 2]; 4],
    /// glows past the edge of what's painted, onto the see-through HUD
    pub spills: bool,
}

impl Placed<'_> {
    // The columns or rows it can reach of a picture `len` of them long.
    fn span(
        &self,
        axis: usize,
        origin: [f32; 2],
        unit: [f32; 2],
        len: usize,
    ) -> std::ops::Range<usize> {
        let at = self.corners.map(|c| (c[axis] - origin[axis]) / unit[axis]);
        let low = at.into_iter().fold(f32::MAX, f32::min).floor().max(0.);
        let high = at.into_iter().fold(f32::MIN, f32::max).ceil().max(0.);
        (low as usize).min(len)..(high as usize).min(len)
    }
}

/// Lays each of `placed` in turn on premultiplied RGBA whose pixel (x, y) has
/// its middle at `origin + (x + 0.5, y + 0.5) * unit` on the canvas. Big ones,
/// such as a flash over the whole screen, are shared out in bands of rows.
pub(super) fn paint_all(
    pixels: &mut [u8],
    width: usize,
    origin: [f32; 2],
    unit: [f32; 2],
    placed: &[Placed],
) {
    if width == 0 {
        return;
    }
    let height = pixels.len() / 4 / width;
    let work: usize = placed
        .iter()
        .map(|p| p.span(0, origin, unit, width).len() * p.span(1, origin, unit, height).len())
        .sum();
    // A thread costs about as much as this many pixels.
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let threads = (work / 20_000).clamp(1, cores.min(8));
    if threads == 1 {
        for p in placed {
            paint(pixels, width, origin, unit, 0, p);
        }
        return;
    }
    // Only the rows they reach, or most threads would have nothing to do.
    let spans = placed.iter().map(|p| p.span(1, origin, unit, height));
    let spans = spans.filter(|s| !s.is_empty());
    let Some(reach) = spans.reduce(|a, b| a.start.min(b.start)..a.end.max(b.end)) else {
        return;
    };
    let rows = reach.len().div_ceil(threads).max(1);
    let pixels = &mut pixels[reach.start * width * 4..reach.end * width * 4];
    std::thread::scope(|scope| {
        for (n, band) in pixels.chunks_mut(rows * width * 4).enumerate() {
            let first = reach.start + n * rows;
            scope.spawn(move || {
                for p in placed {
                    paint(band, width, origin, unit, first, p);
                }
            });
        }
    });
}

// `pixels` starts at row `first` of the whole picture.
fn paint(
    pixels: &mut [u8],
    width: usize,
    origin: [f32; 2],
    unit: [f32; 2],
    first: usize,
    placed: &Placed,
) {
    let [p0, p1, p2, _] = placed.corners;
    // The quad is a parallelogram from p0: s runs to p2 and t to p1.
    let a = [p2[0] - p0[0], p2[1] - p0[1]];
    let b = [p1[0] - p0[0], p1[1] - p0[1]];
    let area = a[0] * b[1] - a[1] * b[0];
    if area.abs() < 1e-3 {
        return;
    }
    let height = first + pixels.len() / 4 / width;
    let columns = placed.span(0, origin, unit, width);
    let lines = placed.span(1, origin, unit, height);
    let sprite = placed.sprite;
    let [tw, th] = sprite.size.map(|v| v as usize);
    let tint = sprite.color[0].map(|c| c.clamp(0., 1.));
    let one_tint = sprite.color[1..3].iter().all(|c| *c == sprite.color[0]);
    // A flat sheet of one color needs no sampling.
    let one_color = one_tint
        && columns.len() * lines.len() > sprite.pixels.len()
        && sprite.pixels.iter().all(|p| *p == sprite.pixels[0]);
    let flat = one_color.then(|| Flat::new(sprite, tint, placed.spills));
    for y in lines.start.max(first)..lines.end {
        let row = &mut pixels[4 * (y - first) * width..][..4 * width];
        let dy = origin[1] + (y as f32 + 0.5) * unit[1] - p0[1];
        for x in columns.clone() {
            let dx = origin[0] + (x as f32 + 0.5) * unit[0] - p0[0];
            let s = (dx * b[1] - dy * b[0]) / area;
            let t = (a[0] * dy - a[1] * dx) / area;
            if !(0.0..=1.0).contains(&s) || !(0.0..=1.0).contains(&t) {
                continue;
            }
            let px: &mut [u8; 4] = (&mut row[4 * x..][..4]).try_into().unwrap();
            if let Some(flat) = &flat {
                flat.lay(px);
                continue;
            }
            let mix = |v0: f32, v1: f32, v2: f32| v0 + s * (v2 - v0) + t * (v1 - v0);
            let u = mix(sprite.uv[0][0], sprite.uv[1][0], sprite.uv[2][0]);
            let v = mix(sprite.uv[0][1], sprite.uv[1][1], sprite.uv[2][1]);
            let fx = (u * tw as f32 - 0.5).clamp(0., (tw - 1) as f32);
            let fy = ((1. - v) * th as f32 - 0.5).clamp(0., (th - 1) as f32);
            let (x0, y0) = (fx as usize, fy as usize);
            let (x1, y1) = ((x0 + 1).min(tw - 1), (y0 + 1).min(th - 1));
            let (upper, lower) = (&sprite.pixels[y0 * tw..], &sprite.pixels[y1 * tw..]);
            let near = [upper[x0], upper[x1], lower[x0], lower[x1]];
            // Most of a glow's square is empty.
            let any = near.iter().fold(0, |sum, p| sum | u32::from_le_bytes(*p));
            if any >> 24 == 0 || sprite.additive && any & 0xff_ffff == 0 {
                continue;
            }
            let (kx, ky) = (fx - x0 as f32, fy - y0 as f32);
            let mut color = [0.; 4];
            for (c, out) in color.iter_mut().enumerate() {
                let [a, b, d, e] = near.map(|p| f32::from(p[c]));
                let top = a * (1. - kx) + b * kx;
                let low = d * (1. - kx) + e * kx;
                *out = top * (1. - ky) + low * ky;
            }
            if one_tint {
                for (c, tint) in color.iter_mut().zip(tint) {
                    *c *= tint;
                }
            } else {
                for (c, out) in color.iter_mut().enumerate() {
                    let [c0, c1, c2] = [0, 1, 2].map(|n: usize| sprite.color[n][c]);
                    *out *= mix(c0, c1, c2).clamp(0., 1.);
                }
            }
            lay(px, color, sprite.additive, placed.spills);
        }
    }
}

// Puts one color, each part up to 255, over or onto a pixel.
#[inline]
fn lay(px: &mut [u8; 4], color: [f32; 4], additive: bool, spills: bool) {
    let alpha = color[3] / 255.;
    if alpha <= 0. {
        return;
    }
    // Never past what the pixel covers, or the HUD stops compositing.
    let cover = f32::from(px[3]);
    let kept = if additive { 1. } else { 1. - alpha };
    let mut lit = [0.; 3];
    for (c, out) in lit.iter_mut().enumerate() {
        *out = color[c] * alpha + f32::from(px[c]) * kept;
    }
    let out_alpha = if !additive {
        alpha * 255. + cover * kept
    } else if spills {
        lit.into_iter().fold(cover, f32::max).min(255.)
    } else {
        cover
    };
    // Adding a half and cutting rounds these, and is far quicker than round.
    for (to, lit) in px.iter_mut().zip(lit) {
        *to = ((lit + 0.5) as u8).min(out_alpha as u8);
    }
    px[3] = (out_alpha + 0.5) as u8;
}

// What a single color does to each value a pixel can hold.
struct Flat {
    color: [f32; 4],
    additive: bool,
    spills: bool,
    parts: [[u8; 256]; 3],
    // The most a part may be, and the new cover.
    covers: [[u8; 2]; 256],
}

impl Flat {
    fn new(sprite: &Sprite, tint: [f32; 4], spills: bool) -> Self {
        let texel = sprite.pixels[0];
        let color: [f32; 4] = std::array::from_fn(|c| f32::from(texel[c]) * tint[c]);
        let alpha = color[3] / 255.;
        let part = |c: usize, v: usize| (color[c] * alpha + v as f32 * (1. - alpha) + 0.5) as u8;
        Self {
            color,
            additive: sprite.additive,
            spills,
            parts: std::array::from_fn(|c| std::array::from_fn(|v| part(c, v))),
            covers: std::array::from_fn(|v| {
                let out = alpha * 255. + v as f32 * (1. - alpha);
                [out as u8, (out + 0.5) as u8]
            }),
        }
    }

    #[inline]
    fn lay(&self, px: &mut [u8; 4]) {
        if self.additive || self.color[3] <= 0. {
            return lay(px, self.color, self.additive, self.spills);
        }
        let [most, cover] = self.covers[usize::from(px[3])];
        for (to, part) in px.iter_mut().zip(&self.parts) {
            *to = part[usize::from(*to)].min(most);
        }
        px[3] = cover;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // One pixel at a time, straight from the sums. What the painter above has
    // to match.
    fn plain(pixels: &mut [u8], width: usize, origin: [f32; 2], unit: [f32; 2], placed: &Placed) {
        let [p0, p1, p2, _] = placed.corners;
        // The quad is a parallelogram from p0: s runs to p2 and t to p1.
        let a = [p2[0] - p0[0], p2[1] - p0[1]];
        let b = [p1[0] - p0[0], p1[1] - p0[1]];
        let area = a[0] * b[1] - a[1] * b[0];
        if area.abs() < 1e-3 || width == 0 {
            return;
        }
        let height = pixels.len() / 4 / width;
        let span = |axis: usize, len: usize| {
            let at = placed
                .corners
                .map(|c| (c[axis] - origin[axis]) / unit[axis]);
            let low = at.into_iter().fold(f32::MAX, f32::min).floor().max(0.);
            let high = at.into_iter().fold(f32::MIN, f32::max).ceil().max(0.);
            (low as usize).min(len)..(high as usize).min(len)
        };
        let sprite = placed.sprite;
        let [tw, th] = sprite.size.map(|v| v as usize);
        for y in span(1, height) {
            for x in span(0, width) {
                let d = [
                    origin[0] + (x as f32 + 0.5) * unit[0] - p0[0],
                    origin[1] + (y as f32 + 0.5) * unit[1] - p0[1],
                ];
                let s = (d[0] * b[1] - d[1] * b[0]) / area;
                let t = (a[0] * d[1] - a[1] * d[0]) / area;
                if !(0.0..=1.0).contains(&s) || !(0.0..=1.0).contains(&t) {
                    continue;
                }
                let mix = |v0: f32, v1: f32, v2: f32| v0 + s * (v2 - v0) + t * (v1 - v0);
                let [u, v] =
                    std::array::from_fn(|c| mix(sprite.uv[0][c], sprite.uv[1][c], sprite.uv[2][c]));
                let fx = (u * tw as f32 - 0.5).clamp(0., (tw - 1) as f32);
                let fy = ((1. - v) * th as f32 - 0.5).clamp(0., (th - 1) as f32);
                let (x0, y0) = (fx as usize, fy as usize);
                let (x1, y1) = ((x0 + 1).min(tw - 1), (y0 + 1).min(th - 1));
                let (kx, ky) = (fx - x0 as f32, fy - y0 as f32);
                let texel: [f32; 4] = std::array::from_fn(|c| {
                    let at = |x: usize, y: usize| f32::from(sprite.pixels[y * tw + x][c]);
                    let top = at(x0, y0) * (1. - kx) + at(x1, y0) * kx;
                    let low = at(x0, y1) * (1. - kx) + at(x1, y1) * kx;
                    top * (1. - ky) + low * ky
                });
                if texel[3] <= 0. || sprite.additive && texel[..3] == [0.; 3] {
                    continue;
                }
                let color: [f32; 4] = std::array::from_fn(|c| {
                    texel[c]
                        * mix(sprite.color[0][c], sprite.color[1][c], sprite.color[2][c])
                            .clamp(0., 1.)
                });
                let alpha = color[3] / 255.;
                if alpha <= 0. {
                    continue;
                }
                let px = &mut pixels[4 * (y * width + x)..][..4];
                // Never past what the pixel covers, or the HUD stops compositing.
                let cover = f32::from(px[3]);
                let kept = if sprite.additive { 1. } else { 1. - alpha };
                let lit: [f32; 3] =
                    std::array::from_fn(|c| color[c] * alpha + f32::from(px[c]) * kept);
                let out_alpha = if !sprite.additive {
                    alpha * 255. + cover * kept
                } else if placed.spills {
                    lit.into_iter().fold(cover, f32::max).min(255.)
                } else {
                    cover
                };
                for c in 0..3 {
                    px[c] = lit[c].round().clamp(0., out_alpha) as u8;
                }
                px[3] = out_alpha.round() as u8;
            }
        }
    }
    fn sheet(size: [u32; 2], flat: bool) -> std::sync::Arc<Vec<[u8; 4]>> {
        let [w, h] = size;
        let texel = |i: u32| match (flat, i % 5) {
            (true, _) => [255; 4],
            (_, 0) => [0; 4],
            _ => [i * 37, i * 11, i * 5, i * 91].map(|v| (v % 256) as u8),
        };
        std::sync::Arc::new((0..w * h).map(texel).collect())
    }

    #[test]
    fn effects_look_the_same_as_painted_one_pixel_at_a_time() {
        let whole = [[-725., 87.], [-725., 1230.], [1560., 87.], [1560., 1230.]];
        let glow = [[331., 573.], [331., 745.], [503., 573.], [503., 745.]];
        let bolt = [[382., 645.], [436., 692.], [398., 626.], [452., 673.]];
        let ground: Vec<u8> = (0..1280usize * 720)
            .flat_map(|i| {
                let cover = if i % 3 == 0 { 255 } else { (i * 7 % 256) as u8 };
                [i * 13, i * 29, i * 3]
                    .map(|v| (v % 256) as u8 % cover.saturating_add(1).max(1))
                    .into_iter()
                    .chain([cover])
            })
            .collect();
        for corners in [whole, glow, bolt] {
            for case in 0..16 {
                let [flat, additive, spills, shaded] = [1, 2, 4, 8].map(|bit| case & bit != 0);
                let tint = [0.976, 1., 0.9, 0.161];
                let mut color = [tint; 4];
                if shaded {
                    color[1] = [0.2, 0.4, 1., 0.9];
                    color[3] = color[1];
                }
                let size = if flat { [32, 32] } else { [64, 32] };
                let sprite = Sprite {
                    corners: [[0.; 2]; 4],
                    uv: [[0., 1.], [0., 0.], [1., 1.], [1., 0.]],
                    color,
                    size,
                    pixels: sheet(size, flat),
                    additive,
                    number: false,
                };
                let placed = Placed {
                    sprite: &sprite,
                    corners,
                    spills,
                };
                // On the canvas, and on a finer picture of one card.
                for (width, len, origin, unit) in [
                    (1280, 1280 * 720 * 4, [0., 0.], [1., 1.]),
                    (154, 154 * 256 * 4, [363., 525.], [110. / 154., 183. / 256.]),
                    (308, 308 * 512 * 4, [363., 525.], [110. / 308., 183. / 512.]),
                ] {
                    let mut now = ground[..len].to_vec();
                    let mut before = now.clone();
                    paint_all(&mut now, width, origin, unit, std::slice::from_ref(&placed));
                    plain(&mut before, width, origin, unit, &placed);
                    let far = now.iter().zip(&before).map(|(a, b)| a.abs_diff(*b)).max();
                    assert!(far <= Some(1), "{corners:?} case {case}: {far:?}");
                }
            }
        }
    }
}
