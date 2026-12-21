//! The condition, splash, rotating ring and portrait glow have separate
//! lifetimes. Sample them together before the battle display queue.
use crate::pages::{byte, half};
use tiny_skia::{BlendMode, FilterQuality, Pixmap, PixmapPaint, Transform};
use zakuro_core::memory::Memory;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Pose {
    pub center: [i16; 2], // raw lower-screen coordinates
    pub alpha: f32,
    pub scale: f32,
    pub radians: f32,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Frame {
    pub dim: f32,
    pub word: Pose,
    pub ring: Pose,
    pub badge: bool,
    pub light: Option<[u8; 3]>,
}

fn yellow(tick: u16) -> [u8; 3] {
    let d = (tick % 30).abs_diff(15);
    [(102, 255), (72, 180), (8, 22)].map(|(lo, hi)| (hi - (hi - lo) * d / 15) as u8)
}

impl Pose {
    fn read(m: &Memory, addr: u32, id: u32) -> Option<Self> {
        if m.plain_read32(addr)? != 21 || m.plain_read32(addr + 4)? != id {
            return None;
        }
        let alpha = f32::from_bits(m.plain_read32(addr + 0x20)?);
        if !(alpha > 0. && alpha <= 1.) {
            return None;
        }
        let center = m.plain_read32(addr + 0x18)?;
        Some(Self {
            center: [center as i16, (center >> 16) as i16],
            alpha,
            scale: f32::from_bits(m.plain_read32(addr + 0x24)?),
            radians: if id == 3006 {
                f32::from_bits(m.plain_read32(addr + 0x30)?)
            } else {
                0.
            },
        })
    }
}

impl Frame {
    pub fn read(m: &Memory, base: u32, slot: usize, active: bool) -> Self {
        if !active {
            return Self::default();
        }
        let slot = slot as u32;
        let sprite =
            |offset, id| Pose::read(m, base + offset + 0x8c * slot, id).unwrap_or_default();
        Self::new(
            half(m, base + 0x7db0 + 2 * slot).unwrap_or(0),
            half(m, base + 0x7dba + 2 * slot).unwrap_or(0),
            byte(m, base + 0x7dd8 + slot) == Some(1),
            sprite(0x3830, 456).alpha,
            sprite(0x3a60, 3002),
            sprite(0x3c90, 3006),
        )
    }

    // Sample this whole value together, ahead of the presentation queue.
    fn new(phase: u16, tick: u16, badge: bool, dim: f32, word: Pose, ring: Pose) -> Self {
        if !(1..=5).contains(&phase) {
            return Self::default();
        }
        let mut f = Self {
            badge: phase >= 4 && badge,
            ..Self::default()
        };
        if phase == 5 {
            f.light = Some(yellow(tick));
        } else {
            if (0.0..=1.0).contains(&dim) {
                f.dim = dim;
            }
            if phase >= 2 {
                f.word = word;
            }
            if phase == 3 {
                f.ring = ring;
            }
        }
        f
    }
}

pub struct Art {
    mask: Pixmap,
    word: Pixmap,
    ring: Pixmap,
}
impl Art {
    pub fn load(atlas: &crate::iv_art::Atlas) -> Option<Self> {
        let src = atlas.layer("battlelow", 2, 0)?;
        let mut word = atlas.layer("battlelow", 3, 2)?.clone();
        let ring = crate::iv_art::tint(atlas.layer("battlelow", 3, 6)?.clone(), [114, 224, 39]);
        crate::iv_art::tint_vertical(&mut word, [114, 224, 39], [180, 255, 130]);
        let scale = if atlas.hd_cards() { 2 } else { 1 };
        let mut mask = Pixmap::new(77 * scale, 169 * scale)?;
        crate::iv_art::blit(
            &mut mask,
            src,
            [0, 0, (77 * scale) as i32, (169 * scale) as i32],
            1.,
        );
        Some(Self { mask, word, ring })
    }

    /// Call on the opaque card, before badge and action order.
    /// The card pixmap itself clips the enlarged splash to this member.
    pub fn draw(&self, dst: &mut Pixmap, slot: usize, f: Frame) {
        let scale = self.mask.width() / 77;
        let width = self.mask.width();
        let stride = width as usize * 4;
        if f == Frame::default() || slot >= 4 || dst.width() != width || dst.height() <= 39 * scale
        {
            return;
        }
        let height = dst.height() - 39 * scale;
        let body = &mut dst.data_mut()[39 * scale as usize * stride..];
        if let Some(rgb) = f.light {
            for (row, mask) in body
                .chunks_exact_mut(stride)
                .zip(self.mask.data().chunks_exact(stride))
            {
                for (px, m) in row[4 * scale as usize..]
                    .chunks_exact_mut(4)
                    .zip(mask.chunks_exact(4))
                {
                    let alpha = px[3];
                    for (a, c) in px[..3].iter_mut().zip(rgb) {
                        *a = a
                            .saturating_add(((u16::from(c) * u16::from(m[0]) + 127) / 255) as u8)
                            .min(alpha);
                    }
                }
            }
            return;
        }
        if f.dim > 0. && f.dim <= 1. {
            let factor = 255 - (128. * f.dim).round() as u16;
            for row in body.chunks_exact_mut(stride).take(130 * scale as usize) {
                for px in row[4 * scale as usize..76 * scale as usize * 4].chunks_exact_mut(4) {
                    for c in &mut px[..3] {
                        *c = ((u16::from(*c) * factor + 127) / 255) as u8;
                    }
                }
            }
        }
        let Some(mut portrait) = tiny_skia::PixmapMut::from_bytes(body, width, height) else {
            return;
        };
        for (tex, pose, add) in [(&self.word, f.word, false), (&self.ring, f.ring, true)] {
            if !(pose.alpha > 0.
                && pose.alpha <= 1.
                && pose.scale > 0.
                && pose.scale <= 4.
                && pose.radians.is_finite())
            {
                continue;
            }
            let x = f32::from(pose.center[0]) - (3 + 79 * slot) as f32;
            let y = f32::from(pose.center[1]) - 41.;
            let (s, c) = if add {
                pose.radians.sin_cos()
            } else {
                (0., 1.)
            };
            // The guest publishes centres in the 77-wide card grid. The
            // word and ring may themselves come from a scaled replacement.
            let size = if add { 64. } else { 80. };
            let zoom = pose.scale * scale as f32 * (size / tex.width() as f32);
            let (x, y) = (x * scale as f32, y * scale as f32);
            let (s, c) = (s * zoom, c * zoom);
            let (w, h) = (tex.width() as f32 / 2., tex.height() as f32 / 2.);
            let tr = Transform::from_row(c, s, -s, c, x - c * w + s * h, y - s * w - c * h);
            let paint = PixmapPaint {
                quality: FilterQuality::Bilinear,
                opacity: pose.alpha,
                blend_mode: if add {
                    BlendMode::Plus
                } else {
                    BlendMode::SourceOver
                },
            };
            // 0x261254 and 0x261260 both submit the same rotating sprite.
            for _ in 0..if add { 2 } else { 1 } {
                portrait.draw_pixmap(0, 0, tex.as_ref(), &paint, tr, None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn brightening_is_clipped_below_the_vitals() {
        let mut white = Pixmap::new(77, 169).unwrap();
        white.fill(tiny_skia::Color::WHITE);
        let art = Art {
            mask: white.clone(),
            word: white.clone(),
            ring: white,
        };
        let mut card = Pixmap::new(77, 128).unwrap();
        card.fill(tiny_skia::Color::BLACK);
        let header = card.data()[..39 * 77 * 4].to_vec();
        art.draw(
            &mut card,
            0,
            Frame {
                light: Some(yellow(15)),
                ..Default::default()
            },
        );
        assert_eq!(&card.data()[..39 * 77 * 4], &header[..]);
        assert_eq!(&card.data()[(39 * 77 + 1) * 4..][..4], &[255, 180, 22, 255]);
    }
    #[test]
    fn splash_gives_way_to_badge_and_then_portrait_pulse() {
        let pose = Pose {
            alpha: 1.,
            scale: 1.,
            ..Pose::default()
        };
        let sample = |phase| Frame::new(phase, 0, true, 1., pose, pose);
        assert_eq!(sample(0), Frame::default());
        assert_eq!(sample(1).word.alpha, 0.);
        assert_eq!(sample(2).word, pose);
        assert_eq!(sample(2).ring.alpha, 0.);
        assert_eq!(sample(3).ring, pose);
        assert!(!sample(3).badge);
        assert!(sample(4).badge);
        assert_eq!(sample(4).light, None);
        assert_eq!(sample(5).light, Some([102, 72, 8]));
        assert_eq!(sample(5).dim, 0.);
        assert_eq!(yellow(15), [255, 180, 22]);
        assert_eq!(yellow(30), yellow(0));
    }
}
