//! The view of a place beside a town's list. As on the lower screen it stays
//! a moment after the cursor has moved on, and then fades into the next one.
use super::*;

/// Ticks from the last move until the next view comes in.
const WAIT: u64 = 14;
/// It comes in evenly, by a step every other tick.
const STEPS: u64 = 10;

#[derive(Default)]
pub(super) struct Scenery {
    shown: Option<u16>,
    next: Option<(u16, u64)>,
    wanted: Option<u16>,
    seen: Option<u64>,
    /// When the one before was, or will be, in place.
    free: u64,
    level: u8,
}

impl Scenery {
    pub(super) const AREA: Box2 = [39, 220, 400, 240];

    /// Whether it looks different from the tick before. A town that was away
    /// has its view at once.
    pub(super) fn sample(&mut self, image: Option<u16>, tick: u64) -> bool {
        let before = (self.shown, self.next.map(|n| n.0), self.level);
        let kept = self
            .seen
            .replace(tick)
            .is_some_and(|t| (t..=t + 30).contains(&tick));
        if !kept || image.is_none() || self.shown.is_none() {
            *self = Self {
                shown: image,
                wanted: image,
                seen: Some(tick),
                ..Default::default()
            };
        }
        if let Some((id, start)) = self.next.filter(|n| tick >= n.1 + 2 * STEPS) {
            self.shown = Some(id);
            self.free = self.free.max(start + 2 * STEPS);
            self.next = None;
        }
        if image != self.wanted {
            self.wanted = image;
            // One that is on its way in arrives first.
            if let Some((_, start)) = self.next.filter(|n| tick >= n.1) {
                self.free = start + 2 * STEPS;
            } else {
                self.next = None;
            }
            self.free = self.free.max(tick + WAIT);
        }
        if self.next.is_none() && self.wanted != self.shown {
            self.next = self.wanted.map(|id| (id, self.free.max(tick)));
        }
        self.level = match self.next {
            Some((_, start)) if tick >= start => ((tick - start) / 2 + 1).min(STEPS) as u8,
            _ => 0,
        };
        let coming = |level: u8, id: Option<u16>| id.filter(|_| level > 0);
        (
            self.shown,
            coming(self.level, self.next.map(|n| n.0)),
            self.level,
        ) != (before.0, coming(before.2, before.1), before.2)
            && image.is_some()
    }

    pub(super) fn leave(&mut self) {
        self.seen = None;
    }

    /// What is on show, with how strong each is.
    fn layers(&self) -> [(Option<u16>, f32); 2] {
        let next = self.next.filter(|_| self.level > 0).map(|n| n.0);
        [
            (self.shown, 1.),
            (next, f32::from(self.level) / STEPS as f32),
        ]
    }
}

impl Ui {
    pub(super) fn scenery(&mut self) {
        for (id, part) in self.scenery.layers() {
            if let Some(Some(image)) = id.and_then(|id| self.previews.get(&id)) {
                crate::iv_art::blit(&mut self.canvas, image, Scenery::AREA, part);
            }
        }
    }

    /// Paint the view again, by itself.
    pub(super) fn step_scenery(&mut self) {
        self.scenery();
        let [x, y, w, h] = place(Scenery::AREA, self.canvas.zoom);
        let [mut l, mut t, mut r, mut b] = [x, y, x + w, y + h].map(|v| v as u32);
        if let Some([old]) = self.damage {
            [l, t] = [l.min(old[0]), t.min(old[1])];
            [r, b] = [r.max(old[2]), b.max(old[3])];
        }
        self.damage = Some([[l, t, r, b]]);
        self.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ticks at which it changes, given when each place is chosen.
    fn changes(moves: &[(u64, u16)]) -> Vec<u64> {
        let mut s = Scenery::default();
        let mut image = 1;
        (0..120)
            .filter(|&tick| {
                if let Some(m) = moves.iter().find(|m| m.0 == tick) {
                    image = m.1;
                }
                s.sample(Some(image), tick) && tick > 0
            })
            .collect()
    }

    fn fade(start: u64) -> Vec<u64> {
        (0..STEPS).map(|n| start + 2 * n).collect()
    }

    /// Each fade ends as the new view becomes the only one.
    fn seen(moves: &[(u64, u16)], fades: &[u64]) {
        let mut want: Vec<u64> = Vec::new();
        for &start in fades {
            want.extend(fade(start));
            want.push(start + 2 * STEPS);
        }
        // One can end as the next begins.
        want.dedup();
        assert_eq!(changes(moves), want);
    }

    #[test]
    fn views_follow_the_cursor_as_recorded() {
        seen(&[(7, 2)], &[21]);
        // A move while the first is still waited for starts that again.
        seen(&[(7, 2), (15, 3)], &[29]);
        // One that is coming in does so to its end.
        seen(&[(7, 2), (31, 3)], &[21, 45]);
        seen(&[(7, 2), (22, 3)], &[21, 41]);
        // Back where it was nothing happens.
        seen(&[(7, 2), (12, 1)], &[]);
    }

    #[test]
    fn a_town_starts_with_its_view() {
        let mut s = Scenery::default();
        s.sample(Some(1), 5);
        assert_eq!(s.layers()[0].0, Some(1));
        s.leave();
        s.sample(Some(4), 6);
        assert_eq!((s.layers()[0].0, s.level), (Some(4), 0));
        s.sample(Some(5), 100);
        assert_eq!((s.layers()[0].0, s.level), (Some(5), 0));
    }

    #[test]
    fn the_fade_repaints_only_the_view_and_leaves_no_trace() {
        let town = |image: u16| {
            View::Town(crate::town::Town {
                area: 0,
                rows: vec!["A".into(), "B".into()],
                row: 0,
                image: Some(image),
                help: ["Help.".into(), String::new()],
                keys: vec![],
            })
        };
        let open = |first: u16| {
            let mut ui = Ui::new(None, 1.6).unwrap();
            for (id, color) in [(1, [200, 40, 40, 255]), (2, [40, 40, 200, 255])] {
                let mut image = Pixmap::new(160, 96).unwrap();
                for p in image.data_mut().chunks_exact_mut(4) {
                    p.copy_from_slice(&color);
                }
                ui.previews.insert(id, Some(image));
            }
            for tick in 1..=64 {
                ui.scenery_due |= ui.scenery.sample(Some(first), tick);
                ui.update(&town(first), tick, None);
            }
            ui
        };
        let mut ui = open(1);
        let before = ui.layer().data().to_vec();
        let mut partly = 0;
        for tick in 65..=128 {
            ui.scenery_due |= ui.scenery.sample(Some(2), tick);
            ui.update(&town(2), tick, None);
            if tick == 78 {
                assert!(ui.layer().data() == before);
            }
            partly += u32::from(ui.scenery.level > 0 && ui.damage.is_some());
        }
        assert_eq!(partly, 2 * STEPS as u32);
        let mut fresh = open(2);
        for tick in 65..=128 {
            fresh.update(&town(2), tick, None);
        }
        assert!(ui.layer().data() == fresh.layer().data());
    }
}
