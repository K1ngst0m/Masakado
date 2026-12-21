//! IV target strip. Each selectable slot may represent several face cells.
use crate::iv_art::Atlas;
use tiny_skia::{Color, Pixmap};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Targets {
    pub species: Vec<u16>,
    pub marks: u16,
    pub horde: Option<[u16; 5]>,
}

/// The sprite clock keeps running when the cursor switches enemies and
/// when the next party member takes over. Use display time only during
/// transitions where the eye sprite has not been installed yet.
pub fn eye_light(read: impl Fn(u32) -> Option<u32>, frame: u64) -> [u8; 3] {
    let phase = if read(0x368c) == Some(21) && read(0x3690) == Some(292) {
        read(0x36e8).and_then(phase)
    } else {
        None
    };
    light(phase.unwrap_or(frame))
}

/// Convert the packed sprite clock at U+0x36e8 to display ticks.
/// Check [U+0x368c] == 21 and [U+0x3690] == 292 in the caller.
/// The effect runs across selections and through a change of actor.
fn phase(packed: u32) -> Option<u64> {
    let t = packed >> 16;
    let index = match packed as u16 {
        10 if t <= 20 => (44 + t) % 62,
        11 if t <= 40 => 3 + t,
        _ => return None,
    };
    Some(u64::from(index) * 2)
}

// Measured from a held selection. One sample lasts two display ticks.
// Index zero corresponds to the first stable positions after the opening slide.
fn light(ticks: u64) -> [u8; 3] {
    const ADD: [[u8; 3]; 62] = [
        [85, 168, 29],
        [87, 171, 29],
        [88, 175, 30],
        [88, 176, 30],
        [88, 176, 30],
        [88, 176, 30],
        [88, 175, 30],
        [88, 172, 29],
        [87, 171, 29],
        [86, 170, 29],
        [85, 168, 29],
        [84, 166, 28],
        [83, 164, 28],
        [80, 162, 28],
        [80, 160, 27],
        [80, 159, 27],
        [80, 158, 27],
        [79, 156, 27],
        [78, 155, 26],
        [78, 153, 26],
        [77, 151, 26],
        [76, 149, 24],
        [75, 148, 24],
        [72, 146, 24],
        [72, 144, 24],
        [72, 142, 24],
        [71, 141, 24],
        [71, 140, 24],
        [70, 138, 24],
        [69, 136, 23],
        [68, 135, 23],
        [67, 133, 23],
        [64, 131, 22],
        [64, 129, 22],
        [64, 128, 22],
        [64, 126, 21],
        [63, 124, 21],
        [62, 122, 21],
        [61, 121, 21],
        [61, 120, 20],
        [60, 118, 20],
        [59, 116, 20],
        [56, 114, 20],
        [56, 113, 19],
        [56, 111, 19],
        [56, 111, 19],
        [56, 114, 20],
        [60, 118, 20],
        [61, 121, 21],
        [63, 124, 21],
        [64, 128, 22],
        [64, 131, 22],
        [68, 135, 23],
        [70, 138, 24],
        [71, 141, 24],
        [72, 144, 24],
        [75, 148, 24],
        [77, 151, 26],
        [78, 155, 26],
        [80, 158, 27],
        [80, 160, 27],
        [83, 164, 28],
    ];
    ADD[((ticks / 2) % 62) as usize]
}

impl Targets {
    // read takes aligned addresses only. Analyze and normal targeting share the same enemy grid.
    pub fn read(
        mode: u32,
        q: u32,
        j: u32,
        is_horde: impl Fn(u16) -> bool,
        read: impl Fn(u32) -> Option<u32>,
    ) -> Option<Self> {
        if !matches!(mode, 6 | 19)
            || q.checked_add(0x2940).is_none()
            || j.checked_add(0x1e98).is_none()
        {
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
    // Approximation for the separate friendly target highlight.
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
    /// Keep the replacement resolution through target highlighting. Transparent cuts retain alpha.
    pub fn draw(
        &self,
        art: &Atlas,
        tile: &mut Pixmap,
        cell: usize,
        light: [u8; 3],
    ) -> Option<usize> {
        if tile.width() != 2 * tile.height() {
            return None;
        }
        let area = [0, 0, tile.width() as i32, tile.height() as i32];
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
    fn eye_light_uses_sprite_clock_across_target_changes() {
        let sample = |id, word, frame| {
            eye_light(
                |offset| match offset {
                    0x368c => Some(21),
                    0x3690 => Some(id),
                    0x36e8 => Some(word),
                    _ => None,
                },
                frame,
            )
        };
        assert_eq!(sample(292, 18 << 16 | 10, 68), [85, 168, 29]);
        assert_eq!(sample(292, 18 << 16 | 10, 7), [85, 168, 29]);
        assert_eq!(sample(292, 20 << 16 | 10, 0), light(4));
        assert_eq!(sample(292, 11, 0), light(6));
        assert_eq!(sample(292, 40 << 16 | 11, 0), light(86));
        assert_eq!(sample(292, 10, 0), light(88));
        for (id, word) in [
            (291, 10),
            (292, 21 << 16 | 10),
            (292, 41 << 16 | 11),
            (292, 12),
        ] {
            assert_eq!(sample(id, word, 128), light(4));
        }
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
