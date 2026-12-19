//! IV USA lower-screen feedback. Read-only and independent of the guest action clock.
use crate::iv_art::{blit, Atlas};
use tiny_skia::{Color, Pixmap};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feedback {
    pub amount: i32,
    pub alpha: u8,
}

fn byte_alpha(bits: u32) -> Option<u8> {
    let a = f32::from_bits(bits);
    (a > 0. && a <= 1.).then(|| (a * 255.).round() as u8)
}

impl Feedback {
    /// hud is [0x439ca8]. Ignore upper-screen damage, stale entries and transparent poses.
    pub fn read(hud: u32, read: impl Fn(u32) -> Option<u32>) -> [Self; 4] {
        let mut party = [Self::default(); 4];
        if hud == 0 || hud.checked_add(0xc208).is_none() {
            return party;
        }
        for i in 0..16 {
            let e = hud + 0x8208 + i * 0x400;
            if read(e + 0x124).map(|x| x as u16) != Some(1) || read(e) != Some(21) {
                continue;
            }
            let Some(alpha) = read(e + 0x20).and_then(byte_alpha) else {
                continue;
            };
            let Some(x) = read(e + 0x118).map(f32::from_bits) else {
                continue;
            };
            let Some(y) = read(e + 0x11c).map(f32::from_bits) else {
                continue;
            };
            if !(0.0..316.).contains(&x) || !(90.0..=120.).contains(&y) {
                continue;
            }
            let sign = match (read(e + 4), read(e + 0x90)) {
                (Some(1000), Some(1002)) => -1,
                (Some(1001), Some(1004)) => 1,
                _ => continue,
            };
            let Some(n @ 1..=99999) = read(e + 0x13c) else {
                continue;
            };
            let f = &mut party[x as usize / 79];
            if alpha >= f.alpha {
                f.amount = sign * n as i32;
                f.alpha = alpha;
            }
        }
        party
    }
    /// Reuse a single 96x44 scratch image for every card. Set the anchor below the vitals.
    pub fn draw(self, art: &Atlas, canvas: &mut Pixmap, buf: &mut Pixmap, x: i32, y: i32) -> bool {
        if (buf.width(), buf.height()) != (96, 44) {
            return false;
        }
        buf.fill(Color::TRANSPARENT);
        let (shade, w, h, alpha) = if self.amount != 0 && self.alpha != 0 {
            let gain = self.amount > 0;
            let digits = self.amount.unsigned_abs().to_string();
            if digits.len() > 5 {
                return false;
            }
            let start = (96 - 12 * digits.len() as i32 - 22) / 2;
            for (i, d) in digits.bytes().enumerate() {
                if !art.sprite(
                    buf,
                    "NUMBERFONT",
                    2,
                    (d - b'0') as u16,
                    [start + i as i32 * 12, 1, 13, 23],
                    1.,
                ) {
                    return false;
                }
            }
            if !art.sprite(
                buf,
                "battlelow",
                1,
                if gain { 4 } else { 2 },
                [start + digits.len() as i32 * 12, 11, 22, 13],
                1.,
            ) || !art.sprite(
                buf,
                "battlelow",
                1,
                u16::from(gain),
                [22, 24, if gain { 53 } else { 51 }, 13],
                1.,
            ) {
                return false;
            }
            (
                if gain { [255, 244, 90] } else { [255, 48, 48] },
                126,
                58,
                self.alpha,
            )
        } else {
            return false;
        };
        for px in buf.data_mut().chunks_exact_mut(4) {
            for i in 0..3 {
                px[i] = ((px[i] as u16 * shade[i] + 127) / 255) as u8
            }
        }
        blit(
            canvas,
            buf,
            [x + (128 - w) / 2, y + (58 - h) / 2, w, h],
            alpha as f32 / 255.,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn displayed_amount_does_not_clamp_to_remaining_health() {
        let pool = |screen, alpha: f32, gain| {
            Feedback::read(4, |p| {
                Some(match p.checked_sub(4 + 0x8208)? {
                    0 => 21,
                    0x124 => screen,
                    0x20 => alpha.to_bits(),
                    0x118 => 119f32.to_bits(),
                    0x11c => 111f32.to_bits(),
                    4 => {
                        if gain {
                            1001
                        } else {
                            1000
                        }
                    }
                    0x90 => {
                        if gain {
                            1004
                        } else {
                            1002
                        }
                    }
                    0x13c => 50,
                    _ => return None,
                })
            })
        };
        assert_eq!(
            pool(1, 0.5, true)[1],
            Feedback {
                amount: 50,
                alpha: 128
            }
        );
        assert_eq!(pool(1, 1., false)[1].amount, -50);
        for empty in [
            pool(0x101, 1., false),
            pool(1, 0., true),
            pool(1, f32::NAN, false),
        ] {
            assert_eq!(empty, [Feedback::default(); 4]);
        }
    }
}
