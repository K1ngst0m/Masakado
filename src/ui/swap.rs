//! A swap, as the guest plays it: the old card drops out through the bottom of
//! its place, fading as it goes, and the new one rises into it.

/// Guest rows at which a dropping card has wholly faded.
pub(super) const DEPTH: i32 = 169;
// Ticks a new face waits for the old one to leave, should no drop ever show.
const PATIENCE: u64 = 180;

// Ticks a card may stay gone with no sight of it rising.
const GONE: u64 = 120;

/// How far down each card is, going by where the guest has the portraits.
#[derive(Default)]
pub(super) struct Drops {
    down: [i32; 4],
    low_since: [u64; 4],
}

impl Drops {
    pub(super) fn follow(&mut self, portraits: &[[f32; 2]], tick: u64) -> [i32; 4] {
        for slot in 0..4 {
            // Straight down from its place: a jolt moves along the diagonal.
            let seen = portraits
                .iter()
                .find(|[x, y]| (x - (79 * slot as i32 - 4) as f32).abs() < 0.5 && *y >= 31.5)
                .map(|[_, y]| ((y - 32.).round() as i32).clamp(0, DEPTH));
            let was = self.down[slot];
            // Once gone, the guest may skip it for a frame as the new picture
            // loads. It is only back when it is seen on its way up.
            let gone = was >= DEPTH - 30 && seen.is_none_or(|d| d == 0);
            if gone && tick.saturating_sub(self.low_since[slot]) < GONE {
                continue;
            }
            // Unseen part way down, it holds where it was.
            let down = seen.unwrap_or(if gone { 0 } else { was });
            if down != was {
                self.low_since[slot] = tick;
            }
            self.down[slot] = down;
        }
        self.down
    }

    pub(super) fn clear(&mut self, slot: usize) {
        self.down[slot] = 0;
    }
}

/// Whose face each card wears. The party changes in memory before the old card
/// has left the screen.
#[derive(Default)]
pub(super) struct Faces {
    held: [Option<(u16, Option<u64>)>; 4],
}

impl Faces {
    pub(super) fn show(&mut self, slot: usize, species: u16, drop: i32, tick: u64) -> u16 {
        let held = &mut self.held[slot];
        if let Some((old, since)) = held.as_mut().filter(|(old, _)| *old != species) {
            let since = *since.get_or_insert(tick);
            // Near the bottom it can't be seen, so the new one takes its place.
            if drop < DEPTH - 30 && tick.saturating_sub(since) < PATIENCE {
                return *old;
            }
        }
        *held = Some((species, None));
        species
    }

    /// Nobody is in this place, so whoever comes next shows at once.
    pub(super) fn clear(&mut self, slot: usize) {
        self.held[slot] = None;
    }

    /// Whether a card still wears its old face, and needs painting again.
    pub(super) fn waiting(&self) -> bool {
        self.held.iter().flatten().any(|(_, since)| since.is_some())
    }
}

/// Lays premultiplied `card` over `under`, both `width` wide, `shift` rows down
/// and `opacity` strong. What passes the bottom is gone.
pub(super) fn sink(under: &mut [u8], card: &[u8], width: usize, shift: usize, opacity: f32) {
    let start = (shift * width * 4).min(under.len());
    for (to, from) in under[start..].chunks_exact_mut(4).zip(card.chunks_exact(4)) {
        let kept = 1. - f32::from(from[3]) / 255. * opacity;
        for (to, &from) in to.iter_mut().zip(from) {
            *to = (f32::from(from) * opacity + f32::from(*to) * kept).round() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_drops_by_its_own_portrait() {
        // Slot three going down, slot one mid-jolt.
        let down = Drops::default().follow(&[[233., 104.], [83., 40.]], 1);
        assert_eq!(down, [0, 0, 0, 72]);
    }

    #[test]
    fn a_gone_card_does_not_flash_back_before_it_rises() {
        let mut drops = Drops::default();
        assert_eq!(drops.follow(&[[154., 201.]], 1)[2], DEPTH);
        assert_eq!(drops.follow(&[], 2)[2], DEPTH);
        assert_eq!(drops.follow(&[[154., 32.]], 3)[2], DEPTH);
        assert_eq!(drops.follow(&[[154., 180.]], 30)[2], 148);
        assert_eq!(drops.follow(&[[154., 54.]], 40)[2], 22);
        assert_eq!(drops.follow(&[[154., 32.]], 42)[2], 0);
    }

    #[test]
    fn the_old_face_stays_until_its_card_is_gone() {
        let mut faces = Faces::default();
        assert_eq!(faces.show(0, 5, 0, 10), 5);
        assert_eq!(faces.show(0, 9, 24, 20), 5);
        assert!(faces.waiting());
        assert_eq!(faces.show(0, 9, DEPTH, 40), 9);
        assert!(!faces.waiting());
    }
}
