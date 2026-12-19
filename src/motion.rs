//! IV command motion in guest display ticks.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Motion {
    context: u64,
    previous: usize,
    current: usize,
    tick: u64,
    changed: u64,
}
impl Motion {
    /// Pass a guest display tick. The final settled frame is invalidated once.
    pub fn advance(&mut self, context: u64, row: usize, tick: u64) -> bool {
        if self.context != context || tick < self.tick || self.tick == 0 {
            *self = Self {
                context,
                previous: row,
                current: row,
                tick,
                changed: tick,
            };
            return true;
        }
        let old = self.tick;
        self.tick = tick;
        if row != self.current {
            self.previous = self.current;
            self.current = row;
            self.changed = tick;
            return true;
        }
        self.previous != self.current && old.saturating_sub(self.changed) < 6 && tick != old
    }
    pub fn lift(self, i: usize) -> f32 {
        if self.previous == self.current {
            return (i == self.current) as u8 as f32;
        }
        let v = (self.tick.saturating_sub(self.changed) as f32 / 6.).min(1.);
        let smooth = v * v * (3. - 2. * v);
        if self.current == i {
            smooth
        } else if self.previous == i {
            1. - smooth
        } else {
            0.
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settles_after_six_ticks() {
        let mut m = Motion::default();
        assert!(m.advance(1, 0, 5));
        assert_eq!(m.lift(0), 1.);
        assert!(!m.advance(1, 0, 6));
        assert!(m.advance(1, 1, 7));
        for n in 1..=6 {
            assert!(m.advance(1, 1, n + 7));
            assert_eq!(m.lift(0) + m.lift(1), 1.)
        }
        assert!(!m.advance(1, 1, 14));
        assert_eq!(m.lift(1), 1.);
        assert!(m.advance(2, 0, 15));
        assert_eq!(m.lift(0), 1.);
    }
}
