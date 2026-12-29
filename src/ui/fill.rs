//! Solid, integer-aligned UI rectangles. Keep Skia's low-precision
//! premultiplied rounding while blending two byte lanes per multiply.
use super::surface::Surface;
use tiny_skia::ColorU8;

pub(super) fn fill(dst: &mut impl Surface, bounds: super::Box2, rgb: u32, a: u8) {
    let (dst, grid) = dst.parts();
    let [x, y, w, h] = grid.place(bounds);
    let pitch = dst.width() as usize;
    let left = x.max(0) as usize;
    let top = y.max(0) as usize;
    let right = x.saturating_add(w).clamp(0, dst.width() as i32) as usize;
    let bottom = y.saturating_add(h).clamp(0, dst.height() as i32) as usize;
    if a == 0 || left >= right || top >= bottom {
        return;
    }
    let [_, r, g, b] = rgb.to_be_bytes();
    let src = ColorU8::from_rgba(r, g, b, a).premultiply();
    let color = [src.red(), src.green(), src.blue(), a];
    let tint = u32::from_le_bytes(color);
    let inv = u32::from(255 - a);
    let pixels = dst.data_mut().as_chunks_mut::<4>().0;
    for row in pixels[top * pitch..bottom * pitch].chunks_exact_mut(pitch) {
        let line = &mut row[left..right];
        if a == 255 {
            line.fill(color);
            continue;
        }
        const LO: u32 = 0x00ff00ff;
        const HI: u32 = 0xff00ff00;
        for pixel in line {
            let d = u32::from_le_bytes(*pixel);
            // Each lane is at most 255*255+255, so no cross-lane carry.
            let rb = ((d & LO) * inv + LO) & HI;
            let ga = (((d >> 8) & LO) * inv + LO) & HI;
            *pixel = tint.wrapping_add((rb >> 8) | ga).to_le_bytes();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::{Paint, Pixmap, Rect, Transform};

    #[test]
    fn clipped_rectangles_match_skia_for_every_opacity() {
        let mut reference = Pixmap::new(113, 67).unwrap();
        let mut seed = 3913u32;
        let mut next = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed
        };
        for p in reference.pixels_mut() {
            let [r, g, b, a] = next().to_le_bytes();
            *p = ColorU8::from_rgba(r, g, b, a).premultiply();
        }
        let mut actual = reference.clone();
        for alpha in 0..=255u8 {
            let x = (next() % 158) as i32 - 40;
            let y = (next() % 72) as i32 - 16;
            let c = next();
            let [_, r, g, b] = c.to_be_bytes();
            let mut paint = Paint::default();
            paint.set_color_rgba8(r, g, b, alpha);
            reference.fill_rect(
                Rect::from_xywh(x as f32, y as f32, 91., 28.).unwrap(),
                &paint,
                Transform::identity(),
                None,
            );
            fill(&mut actual, [x, y, 91, 28], c, alpha);
            assert!(reference.data() == actual.data(), "alpha {alpha}");
        }
    }
}
