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
    /// Whether any of it lands on the canvas rectangle `[x, y, w, h]`.
    pub(super) fn touches(&self, [x, y, w, h]: [f32; 4]) -> bool {
        let low = |a: usize| self.corners.iter().fold(f32::MAX, |n, c| n.min(c[a]));
        let high = |a: usize| self.corners.iter().fold(f32::MIN, |n, c| n.max(c[a]));
        low(0) < x + w && high(0) > x && low(1) < y + h && high(1) > y
    }
}

/// Lays `placed` on premultiplied RGBA whose pixel (x, y) has its middle at
/// `origin + (x + 0.5, y + 0.5) * unit` on the canvas.
pub(super) fn paint(
    pixels: &mut [u8],
    width: usize,
    origin: [f32; 2],
    unit: [f32; 2],
    placed: &Placed,
) {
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
                    * mix(sprite.color[0][c], sprite.color[1][c], sprite.color[2][c]).clamp(0., 1.)
            });
            let alpha = color[3] / 255.;
            if alpha <= 0. {
                continue;
            }
            let px = &mut pixels[4 * (y * width + x)..][..4];
            // Never past what the pixel covers, or the HUD stops compositing.
            let cover = f32::from(px[3]);
            let kept = if sprite.additive { 1. } else { 1. - alpha };
            let lit: [f32; 3] = std::array::from_fn(|c| color[c] * alpha + f32::from(px[c]) * kept);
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
