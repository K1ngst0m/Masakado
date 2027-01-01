//! What a demon takes from the party during a talk, or gives to it. The lower
//! screen has the cards there all along. Here they stand where the demon
//! speaks, so they only come for the hit, between two of its lines.
use crate::battle::Battle;
use crate::game::{ptr, View};
use zakuro_core::memory::Memory;

/// The steps of the cards as a fight opens, here for all of them at once.
const SLIDE: [u16; 11] = [320, 265, 215, 170, 130, 95, 65, 40, 20, 5, 0];
/// The picture is this much behind what the memory says.
const LAG: u64 = 4;

#[derive(Default)]
pub struct Toll {
    shown: Option<Battle>,
    /// When they came, and when the last of the hit was there.
    since: u64,
    hit: u64,
    /// When they began to go.
    gone: Option<u64>,
}

impl Toll {
    /// Pass every tick. The cards to show in place of the view, and how far
    /// they are from their place.
    pub fn sample(&mut self, view: &View, m: &Memory, tick: u64) -> Option<(View, u16)> {
        let talk = matches!(view, View::Actions(_)).then(|| {
            let quiet = crate::game::unspoken(m);
            let now = Battle::toll(m);
            (now, quiet)
        });
        self.step(talk, tick)
    }

    /// `talk` has the party, with whether anything hit it, and whether the
    /// demon is silent.
    fn step(
        &mut self,
        talk: Option<(Option<(Battle, bool)>, bool)>,
        tick: u64,
    ) -> Option<(View, u16)> {
        let Some((Some((battle, hit)), quiet)) = talk else {
            *self = Self::default();
            return None;
        };
        if hit && quiet {
            if self.shown.is_none() {
                self.since = tick;
            }
            self.hit = tick;
            self.gone = None;
        } else if self.shown.is_none() {
            return None;
        }
        self.shown = Some(battle);
        if self.gone.is_none() && (!quiet || tick > self.hit + LAG) {
            self.gone = Some(tick);
        }
        let step = |from: u64| (tick.saturating_sub(from) as usize).min(SLIDE.len() - 1);
        let mut way = SLIDE[step(self.since)];
        if let Some(gone) = self.gone {
            way = way.max(SLIDE[SLIDE.len() - 1 - step(gone)]);
            if way == SLIDE[0] {
                *self = Self::default();
                return None;
            }
        }
        self.shown.clone().map(|b| (View::Battle(b), way))
    }
}

/// Only in a talk: its keys are on the strip, and no command is open.
pub(crate) fn talking(m: &Memory) -> bool {
    ptr(m, 0x43da2c).is_some_and(|r| m.plain_read32(r + 0x498) == Some(0x003b0006))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cards_only_come_for_a_hit_between_two_lines() {
        let mut toll = Toll::default();
        let mut ways = Vec::new();
        for tick in 0..80 {
            let hit = (20..50).contains(&tick);
            let talk = Some((Some((Battle::default(), hit)), tick < 75));
            let way = toll.step(talk, tick).map(|(_, way)| way);
            ways.push(way);
        }
        assert!(ways[..20].iter().all(Option::is_none));
        assert_eq!(ways[20..23], [Some(320), Some(265), Some(215)]);
        // They stay until the last of the hit was on the screen.
        assert!(ways[30..54].iter().all(|way| *way == Some(0)));
        assert_eq!(ways[55..57], [Some(5), Some(20)]);
        assert!(ways[64..].iter().all(Option::is_none));
    }

    #[test]
    fn the_next_line_sends_the_cards_away() {
        let mut toll = Toll::default();
        let at = |toll: &mut Toll, tick, hit, quiet| {
            let talk = Some((Some((Battle::default(), hit)), quiet));
            toll.step(talk, tick).map(|(_, way)| way)
        };
        // Not over a line to begin with.
        assert_eq!(at(&mut toll, 0, true, false), None);
        for tick in 1..20 {
            assert!(at(&mut toll, tick, true, true).is_some());
        }
        assert_eq!(at(&mut toll, 20, true, false), Some(0));
        assert_eq!(at(&mut toll, 21, true, false), Some(5));
        assert_eq!(at(&mut toll, 30, true, false), None);
        // Nor once the talk is over, which has cards of its own.
        assert!(at(&mut toll, 40, true, true).is_some());
        assert_eq!(toll.step(None, 41), None);
    }
}
