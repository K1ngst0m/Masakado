//! IV target strip. Each selectable slot may represent several face cells.
use crate::iv_art::Atlas;
use tiny_skia::{Color, Pixmap};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Targets {
    pub species: Vec<u16>,
    pub marks: u16,
    pub horde: Option<[u16; 5]>,
}

impl Targets {
    // read takes aligned addresses only. During player input only mode 19 owns these slots.
    pub fn read(
        mode: u32,
        q: u32,
        j: u32,
        is_horde: impl Fn(u16) -> bool,
        read: impl Fn(u32) -> Option<u32>,
    ) -> Option<Self> {
        if mode != 19 || q.checked_add(0x2940).is_none() || j.checked_add(0x1e98).is_none() {
            return None;
        }
        let n = read(q + 0x2718)?;
        if !(1..=12).contains(&n) {
            return None;
        }
        let mut s = Self::default();
        for i in 0..n {
            let p = q + 0x2720 + 0x2c * i;
            // The original strip keeps holes in place. A defeated enemy
            // retains its species, initial vitals and sometimes its mark.
            match read(p + 0x18)? {
                0 => {
                    s.species.push(0);
                    continue;
                }
                1 => (),
                _ => return None,
            }
            let id = read(p)? as u16;
            if id == 0 || id > 1200 {
                return None;
            }
            s.species.push(id);
            match read(p + 0x28)? {
                0 => (),
                1 => s.marks |= 1 << i,
                _ => return None,
            }
        }
        if s.marks == 0 {
            return None;
        }
        if n == 1 && is_horde(s.species[0]) && read(j + 0x1e84)? != 0 {
            let mut faces = [0; 5];
            for (i, id) in faces.iter_mut().enumerate() {
                *id = (read(j + 0x1e8c + (i as u32 / 2) * 4)? >> (16 * (i % 2))) as u16;
                if *id >= 640 {
                    return None;
                }
            }
            s.horde = Some(faces);
        }
        Some(s)
    }
    pub fn selectable(&self, slot: usize) -> bool {
        self.species.get(slot).is_some_and(|id| *id != 0)
    }

    pub fn single(&self) -> Option<usize> {
        (self.marks.count_ones() == 1).then(|| self.marks.trailing_zeros() as usize)
    }
    // The selected eye's brightness repeats after 62 pairs of display ticks.
    // Pass ticks since entering selection. Approximate the two slopes of the original.
    pub fn glow(ticks: u64) -> [u8; 3] {
        let phase = ((ticks / 2 + 57) % 62) as i32;
        let g = if phase < 42 {
            178 - phase * 68 / 42
        } else {
            110 + (phase - 42) * 68 / 20
        };
        [(g / 2) as u8, g as u8, ((g + 3) / 7) as u8]
    }
    pub fn cells(&self) -> usize {
        if self.horde.is_some() {
            5
        } else {
            self.species.len()
        }
    }
    /// Draw into a reusable 32x16 scratch before scaling. Transparent cuts retain alpha.
    pub fn draw(
        &self,
        art: &Atlas,
        tile: &mut Pixmap,
        cell: usize,
        light: [u8; 3],
    ) -> Option<usize> {
        if tile.width() != 32 || tile.height() != 16 {
            return None;
        }
        let area = [0, 0, 32, 16];
        tile.fill(Color::TRANSPARENT);
        let slot = if let Some(h) = self.horde {
            art.eye_key(tile, h.get(cell)?.checked_add(1)?, area, 1.)
                .then_some(0)?
        } else {
            if !self.selectable(cell) {
                return None;
            }
            art.eye(tile, *self.species.get(cell)?, area, 1.)
                .then_some(cell)?
        };
        if self.marks.checked_shr(slot as u32)? & 1 != 0 {
            for px in tile.data_mut().chunks_exact_mut(4) {
                let alpha = px[3];
                for k in 0..3 {
                    px[k] = px[k].saturating_add(light[k]).min(alpha);
                }
            }
        }
        Some(slot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dead_slot_keeps_spacing_but_has_no_eye_or_click() {
        let t = Targets::read(
            19,
            0,
            0,
            |_| false,
            |p| match p {
                0x2718 => Some(2),
                0x2738 => Some(0),
                0x274c => Some(320),
                0x2764 | 0x2774 => Some(1),
                _ => None,
            },
        )
        .unwrap();
        assert_eq!(t.cells(), 2);
        assert_eq!(t.single(), Some(1));
        assert!(!t.selectable(0));
        assert!(t.selectable(1));
        assert!(!t.selectable(2));
        assert_eq!(t.species[1], 320);
    }

    #[test]
    fn target_state_expires_on_cast() {
        let read = |mode, mask: u16| {
            Targets::read(
                mode,
                0,
                0,
                |_| false,
                |p| {
                    Some(match p {
                        0x2718 => 2,
                        0x2720 => 335,
                        0x274c => 320,
                        0x2738 | 0x2764 => 1,
                        0x2748 => (mask & 1) as u32,
                        0x2774 => (mask >> 1) as u32,
                        _ => return None,
                    })
                },
            )
        };
        assert_eq!(read(19, 1).unwrap().single(), Some(0));
        assert_eq!(read(19, 2).unwrap().single(), Some(1));
        assert_eq!(read(19, 3).unwrap().single(), None);
        assert!(read(29, 1).is_none());
        assert!(read(8, 2).is_none());
        assert_eq!(Targets::glow(124), Targets::glow(0));
    }
}
