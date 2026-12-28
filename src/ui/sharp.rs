//! Faces copied from the guest, redrawn at the window's own resolution.
//! The HUD canvas is 1280x720, which is smaller than both the guest's scaled
//! picture and most windows.
use std::sync::Arc;

const STRIDE: usize = 1280 * 4;

/// Where a face came from. Its pixel p lands at `origin + p * unit` on the
/// canvas.
#[derive(Clone)]
pub(super) struct Source {
    pub pixels: Arc<Vec<u8>>,
    pub width: u32,
    pub height: u32,
    pub origin: [f32; 2],
    pub unit: [f32; 2],
}

/// A face as it went onto the canvas.
pub(super) struct Patch {
    pub dest: [i32; 4],
    pub painted: Vec<u8>,
    pub source: Source,
}

// The two source pixels either side of a canvas position, and the way between.
fn taps(v: f32, origin: f32, unit: f32, size: u32) -> (usize, usize, f32) {
    let p = ((v - origin) / unit - 0.5).clamp(0., (size - 1) as f32);
    let low = p as usize;
    (low, (low + 1).min(size as usize - 1), p - low as f32)
}

impl Source {
    // Bilinear sample under a point of the canvas, given where it falls across
    // and down. None where any neighbour is see-through: the canvas keeps those.
    #[inline]
    fn sample(
        &self,
        (x0, x1, fx): (usize, usize, f32),
        (y0, y1, fy): (usize, usize, f32),
    ) -> Option<[u8; 4]> {
        let width = self.width as usize;
        let px = |x: usize, y: usize| -> [u8; 4] {
            let at = 4 * (y * width + x);
            self.pixels[at..at + 4].try_into().unwrap()
        };
        let [a, b, c, d] = [px(x0, y0), px(x1, y0), px(x0, y1), px(x1, y1)];
        if a[3] & b[3] & c[3] & d[3] != 255 {
            return None;
        }
        Some(std::array::from_fn(|n| {
            let top = f32::from(a[n]) * (1. - fx) + f32::from(b[n]) * fx;
            let bottom = f32::from(c[n]) * (1. - fx) + f32::from(d[n]) * fx;
            (top * (1. - fy) + bottom * fy + 0.5) as u8
        }))
    }
}

/// The window pixels to lay over the HUD, when canvas (0, 0) sits at `origin`
/// and each canvas pixel covers `k` of them. Only pixels nothing has drawn
/// over since the face was painted are opaque, so the list, outlines, damage
/// numbers and badges stay on top.
pub(super) fn render(
    canvas: &[u8],
    patches: &[Patch],
    origin: [f32; 2],
    k: f32,
) -> Option<([i32; 4], Vec<u8>)> {
    // The window pixels whose centres fall in a canvas rectangle.
    let window = |[x, y, w, h]: [i32; 4]| {
        let edge = |v: i32, o: f32| (o + v as f32 * k - 0.5).ceil() as i32;
        [
            edge(x, origin[0]),
            edge(y, origin[1]),
            edge(x + w, origin[0]),
            edge(y + h, origin[1]),
        ]
    };
    let [left, top, right, bottom] = patches.iter().map(|p| window(p.dest)).reduce(|a, b| {
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    })?;
    let (width, height) = ((right - left).max(0), (bottom - top).max(0));
    let mut out = vec![0; (width * height * 4) as usize];
    // Every frame of an effect comes through here at the window's size, too
    // much for one core. Each thread takes its own band of rows.
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8);
    let band = (height as usize).div_ceil(threads).max(1);
    let row_bytes = (width as usize * 4).max(1);
    std::thread::scope(|scope| {
        for (n, rows) in out.chunks_mut(band * row_bytes).enumerate() {
            let first = top + (n * band) as i32;
            let last = first + (rows.len() / row_bytes) as i32;
            scope.spawn(move || {
                for patch in patches {
                    let [x, y, w, _] = patch.dest;
                    let [l, t, r, b] = window(patch.dest);
                    let source = &patch.source;
                    // The same all the way down a column.
                    let columns: Vec<_> = (l..r)
                        .map(|wx| {
                            let cx = (wx as f32 + 0.5 - origin[0]) / k;
                            let across = taps(cx, source.origin[0], source.unit[0], source.width);
                            (cx as i32, across)
                        })
                        .collect();
                    for wy in t.max(first)..b.min(last) {
                        let cy = (wy as f32 + 0.5 - origin[1]) / k;
                        let row = cy as i32;
                        let down = taps(cy, source.origin[1], source.unit[1], source.height);
                        for (wx, &(col, across)) in (l..r).zip(&columns) {
                            let now = STRIDE * row as usize + 4 * col as usize;
                            let then = 4 * ((row - y) * w + col - x) as usize;
                            if canvas.get(now..now + 4) != patch.painted.get(then..then + 4) {
                                continue;
                            }
                            if let Some(sample) = source.sample(across, down) {
                                let at = 4 * ((wy - first) * width + wx - left) as usize;
                                rows[at..at + 4].copy_from_slice(&sample);
                            }
                        }
                    }
                }
            });
        }
    });
    Some(([left, top, width, height], out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untouched_pixels_are_sharp_and_covered_ones_show_through() {
        // A 4x guest screen, red rising by one for each scaled pixel across.
        let (width, height) = (1280u32, 960u32);
        let pixels: Vec<u8> = (0..width * height)
            .flat_map(|i| [(i % width % 251) as u8, 0, 0, 255])
            .collect();
        let mut canvas = vec![7; STRIDE * 8];
        let patch = Patch {
            dest: [2, 1, 4, 2],
            painted: vec![7; 4 * 8],
            source: Source {
                pixels: pixels.into(),
                width,
                height,
                origin: [2., 1.],
                unit: [0.25; 2],
            },
        };
        // Something drawn over the first pixel of the face.
        canvas[STRIDE + 8] = 9;
        let (rect, out) = render(&canvas, &[patch], [10., 20.], 2.).unwrap();
        assert_eq!(rect, [14, 22, 8, 4]);
        assert_eq!(out[3], 0);
        // The third window column is a quarter canvas pixel past the second:
        // canvas 3.25 is guest 1.25, scaled pixel 4.5.
        assert_eq!(&out[8..12], &[5, 0, 0, 255]);
    }
}
