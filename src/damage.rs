//! IV USA lower-screen feedback. Read-only and independent of the guest action clock.
use crate::iv_art::{blit, Atlas};
use crate::ui::Surface;
use tiny_skia::Color;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feedback {
    pub amount: i32,
    pub alpha: u8,
    mp: bool,
    pub above: bool,
    shift: [i32; 2],
}

fn byte_alpha(bits: u32) -> Option<u8> {
    let a = f32::from_bits(bits);
    (a > 0. && a <= 1.).then(|| (a * 255.).round() as u8)
}

// IV offsets a second hit either down-right or above the first roll.
// Each keeps its own fade clock. Do not discard the upper hit on slot 3.
fn card_slot(x: f32, y: f32) -> Option<usize> {
    if !(0.0..316.).contains(&x) {
        return None;
    }
    let card = x as usize / 79;
    match y {
        90.0..=120.0 => Some(card),
        81.0 if x == 39. + 79. * card as f32 => Some(card + 4),
        128.0 if x == 54. + 79. * card as f32 => Some(card + 4),
        _ => None,
    }
}

/// A result word can outlive its amount or appear alone (Block and Miss).
#[derive(Clone, Copy, PartialEq)]
pub struct HitLabel {
    index: u16,
    alpha: f32,
    scale: f32,
}

impl HitLabel {
    pub fn read(hud: u32, read: impl Fn(u32) -> Option<u32>) -> [Option<Self>; 9] {
        let mut labels = [None; 9];
        if hud == 0 || hud.checked_add(0xc94c).is_none() {
            return labels;
        }
        for i in 0..16 {
            let e = hud + 0xbf4c + i * 0xa0;
            // Low byte is active. The next byte selects the screen (1 = enemy).
            if read(e + 0x98).map(|x| x as u16) != Some(1) || read(e) != Some(21) {
                continue;
            }
            let Some(id @ 1006..=1009) = read(e + 4) else {
                continue;
            };
            let value = |offset| f32::from_bits(read(e + offset).unwrap_or_default());
            let alpha = value(0x20);
            let scale = value(0x24);
            if !(alpha > 0. && alpha <= 1. && scale > 0. && scale <= 2.) {
                continue;
            }
            let (x, y) = (value(0x8c), value(0x90));
            let slot = if (x, y) == (159., 206.) {
                8 // Supporting Samurai, directly underneath the four party cards.
            } else if let Some(slot) = card_slot(x, y) {
                slot
            } else {
                continue;
            };
            let label = &mut labels[slot];
            if label.is_none_or(|old: Self| alpha >= old.alpha) {
                *label = Some(Self {
                    index: (id - 1000) as u16,
                    alpha,
                    scale,
                });
            }
        }
        labels
    }

    pub fn draw(self, art: &Atlas, dst: &mut impl Surface, x: i32, center_y: i32, width: i32) {
        let (w, h) = match self.index {
            6 => (91., 18.),
            7 => (66., 18.),
            8 => (68., 19.),
            _ => (56., 18.),
        };
        // Fit the expanding word above the digits, inside this card's edges.
        let cap = if width < 80 { 20. } else { 34. };
        let scale = (1.3 * self.scale).min((width - 2) as f32 / w).min(cap / h);
        let w = (w * scale).round() as i32;
        let h = (h * scale).round() as i32;
        art.sprite(
            dst,
            "battlelow",
            1,
            self.index,
            [x + (width - w) / 2, center_y - h / 2, w, h],
            self.alpha,
        );
    }
}

impl Feedback {
    /// hud is [0x439ca8]. Ignore upper-screen damage, stale entries and transparent poses.
    pub fn read(hud: u32, read: impl Fn(u32) -> Option<u32>) -> [Self; 8] {
        let mut party = [Self::default(); 8];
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
            let Some(slot) = card_slot(x, y) else {
                continue;
            };
            let (sign, mp) = match (read(e + 4), read(e + 0x90)) {
                (Some(1000), Some(1002)) => (-1, false),
                (Some(1001), Some(1004)) => (1, false),
                (Some(1056), Some(1003)) => (-1, true),
                (Some(1057), Some(1005)) => (1, true),
                _ => continue,
            };
            let Some(n @ 1..=99999) = read(e + 0x13c) else {
                continue;
            };
            let f = &mut party[slot];
            if alpha >= f.alpha {
                f.above = y == 81.;
                // The caption and number have independent 20.12 offsets.
                // The guest slides them in from the right over eight steps.
                f.shift = [0x0c, 0x98].map(|off| {
                    let sub = read(e + off).unwrap_or_default() as i32;
                    (sub.clamp(0, 20 << 12) + 2048) >> 12
                });
                f.amount = sign * n as i32;
                f.mp = mp;
                f.alpha = alpha;
            }
        }
        party
    }
    /// Reuse a single 96x44 scratch image for every card. Set the anchor below the vitals.
    pub fn draw(
        self,
        art: &Atlas,
        canvas: &mut impl Surface,
        buf: &mut impl Surface,
        [x, y, width, height]: [i32; 4],
    ) -> bool {
        let (pixels, grid) = buf.parts();
        let [_, _, w, h] = grid.place([0, 0, 96, 44]).map(|v| v as u32);
        if (pixels.width(), pixels.height()) != (w, h) {
            return false;
        }
        pixels.fill(Color::TRANSPARENT);
        if self.amount == 0 || self.alpha == 0 {
            return false;
        }
        let gain = self.amount > 0;
        let digits = self.amount.unsigned_abs().to_string();
        if digits.len() > 5 {
            return false;
        }
        let suffix = if self.mp { 23 } else { 22 };
        let block = 12 * digits.len() as i32 + suffix;
        let start = ((96 - block) / 2 + self.shift[1]).min(96 - block);
        // NUMBERFONT and battlelow have separate masks for each combination.
        let (font, unit, caption) = match (self.mp, gain) {
            (false, false) => (20, 2, 0),
            (false, true) => (30, 4, 1),
            (true, false) => (40, 3, 56),
            (true, true) => (50, 5, 57),
        };
        for (i, d) in digits.bytes().enumerate() {
            if !art.sprite(
                buf,
                "NUMBERFONT",
                2,
                font + u16::from(d - b'0'),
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
            unit,
            [start + digits.len() as i32 * 12, 11, suffix, 13],
            1.,
        ) || !art.sprite(
            buf,
            "battlelow",
            1,
            caption,
            [22 + self.shift[0], 24, if gain { 53 } else { 51 }, 13],
            1.,
        ) {
            return false;
        }
        let area = [x, y, width, height];
        blit(canvas, buf.parts().0, area, self.alpha as f32 / 255.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hit_words_use_their_own_slots_and_lifetime() {
        let from_pool = |screen, alpha: f32| {
            HitLabel::read(4, |p| {
                let row = p.checked_sub(4 + 0xbf4c)?;
                let n = row / 0xa0;
                let (x, y): (f32, f32) = match n {
                    0 => (40., 111.),
                    1 => (119., 111.),
                    2 => (198., 111.),
                    3 => (277., 111.),
                    4 => (54., 128.),
                    15 => (159., 206.),
                    _ => return None,
                };
                Some(match row % 0xa0 {
                    0 => 21,
                    4 => 1006 + (n % 4),
                    0x20 => alpha.to_bits(),
                    0x24 => 1.5f32.to_bits(),
                    0x8c => x.to_bits(),
                    0x90 => y.to_bits(),
                    0x98 => screen,
                    _ => return None,
                })
            })
        };
        assert_eq!(
            from_pool(1, 1.).map(|p| p.map(|v| v.index)),
            [
                Some(6),
                Some(7),
                Some(8),
                Some(9),
                Some(6),
                None,
                None,
                None,
                Some(9)
            ]
        );
        for inactive in [
            from_pool(0x101, 1.),
            from_pool(0, 1.),
            from_pool(1, 0.),
            from_pool(1, f32::NAN),
        ] {
            assert!(inactive.iter().all(Option::is_none));
        }
    }
    #[test]
    fn upper_hit_keeps_its_own_amount_and_opacity_on_the_last_card() {
        let pool = Feedback::read(4, |p| {
            let row = p.checked_sub(4 + 0x8208)?;
            let (x, y, n, a): (f32, f32, u32, f32) = match row / 0x400 {
                0 => (277., 111., 86, 0.25),
                1 => (276., 81., 83, 0.625),
                _ => return None,
            };
            Some(match row % 0x400 {
                0 => 21,
                4 => 1000,
                0x90 => 1002,
                0x124 => 1,
                0x118 => x.to_bits(),
                0x11c => y.to_bits(),
                0x20 => a.to_bits(),
                0x13c => n,
                _ => return None,
            })
        });
        assert_eq!(
            (pool[3].amount, pool[3].alpha, pool[3].above),
            (-86, 64, false)
        );
        assert_eq!(
            (pool[7].amount, pool[7].alpha, pool[7].above),
            (-83, 159, true)
        );
        assert_eq!(card_slot(159., 206.), None);
    }

    #[test]
    fn spirit_drain_and_chakra_drop_have_distinct_signs_and_require_matching_units() {
        let pool = |caption, unit, amount, slot: usize| {
            Feedback::read(4, |p| {
                Some(match p.checked_sub(4 + 0x8208)? {
                    0 => 21,
                    4 => caption,
                    0x90 => unit,
                    0x124 => 1,
                    0x20 => 1f32.to_bits(),
                    0x118 => (40.0 + 79.0 * slot as f32).to_bits(),
                    0x11c => 111f32.to_bits(),
                    0x13c => amount,
                    _ => return None,
                })
            })
        };
        for (caption, unit, slot, amount) in [
            (1056, 1003, 2, -41i32),
            (1056, 1003, 3, -20),
            (1057, 1005, 1, 16),
        ] {
            let mut expected = [Feedback::default(); 8];
            expected[slot] = Feedback {
                amount,
                alpha: 255,
                mp: true,
                ..Default::default()
            };
            assert_eq!(pool(caption, unit, amount.unsigned_abs(), slot), expected);
        }
        for (caption, unit) in [(1056, 1005), (1057, 1003), (1056, 1002)] {
            assert_eq!(pool(caption, unit, 41, 2), [Feedback::default(); 8]);
        }
    }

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
                alpha: 128,
                mp: false,
                above: false,
                shift: [0, 0],
            }
        );
        assert_eq!(pool(1, 1., false)[1].amount, -50);
        for empty in [
            pool(0x101, 1., false),
            pool(1, 0., true),
            pool(1, f32::NAN, false),
        ] {
            assert_eq!(empty, [Feedback::default(); 8]);
        }
    }
}
