//! What moves while a demon whispers its skills to Flynn, in the steps of the
//! lower screen. The game changes the list at once and then waits for this.
use super::*;
use crate::battle::Entry;

/// A row of Flynn's list whose skill has just been changed.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Change {
    slot: usize,
    /// The skill he had is back, as the choice was undone.
    undone: bool,
    since: u64,
}

#[derive(Default)]
pub(super) struct Whispers {
    list: Vec<Option<u32>>,
    change: Option<Change>,
    waves: u16,
}

/// How a row looks: how far it still has to come, in widths of the list, how
/// much of it shows, and how brightly it is lit.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    away: f32,
    shown: f32,
    lit: f32,
}

const SETTLED: Look = Look {
    away: 0.,
    shown: 1.,
    lit: 0.,
};

impl Change {
    /// The game draws a frame every other tick.
    const TAUGHT: u64 = 37;
    const UNDONE: u64 = 10;

    fn ticks(self) -> u64 {
        if self.undone {
            Self::UNDONE
        } else {
            Self::TAUGHT
        }
    }

    fn look(self, tick: u64) -> Look {
        let passed = tick.saturating_sub(self.since);
        if passed >= self.ticks() {
            return SETTLED;
        }
        let t = passed as f32;
        if self.undone {
            // It dims away before it is there for good.
            return Look {
                shown: 0.65 * (1. - t / Self::UNDONE as f32),
                ..SETTLED
            };
        }
        // The old one is gone. The new one comes over, is lit and calms down.
        let along = |from: f32, to: f32| ((t - from) / (to - from)).clamp(0., 1.);
        Look {
            away: 1. - along(7., 19.),
            shown: along(5., 19.).powf(1.6),
            lit: along(9., 24.) * (1. - along(30., 37.)),
        }
    }
}

/// None, then one, two and three waves from the mouth.
fn waves(tick: u64) -> u16 {
    match tick % 82 {
        0..40 => 0,
        t => 1 + (t - 40) as u16 / 14,
    }
}

impl Whispers {
    /// Whether anything looks different at this tick.
    pub(super) fn sample(&mut self, view: &View, tick: u64) -> bool {
        let View::Lesson(v) = view else {
            let had = self.change.is_some();
            *self = Self::default();
            return had;
        };
        if v.stage != 17 {
            *self = Self::default();
            return false;
        }
        let waves = waves(tick);
        let mut changed = std::mem::replace(&mut self.waves, waves) != waves;
        let list: Vec<_> = v.staged.iter().map(|e| e.id).collect();
        if self.list.len() == list.len() && matches!(v.phase, 2..=5) {
            let mut slots = (0..list.len()).filter(|&i| list[i] != self.list[i]);
            if let (Some(slot), None) = (slots.next(), slots.next()) {
                let taught = v.offered.get(v.source).and_then(|e| e.id);
                self.change = Some(Change {
                    slot,
                    undone: v.phase == 2 || list[slot] != taught,
                    since: tick,
                });
            }
        }
        self.list = list;
        if let Some(change) = self.change {
            changed = true;
            // The last step paints it settled.
            if tick.saturating_sub(change.since) >= change.ticks() {
                self.change = None;
            }
        }
        changed
    }

    fn look(&self, slot: usize, tick: u64) -> Look {
        self.change
            .filter(|c| c.slot == slot)
            .map_or(SETTLED, |c| c.look(tick))
    }
}

fn blend(from: u32, to: u32, part: f32) -> u32 {
    let (a, b) = (from.to_be_bytes(), to.to_be_bytes());
    u32::from_be_bytes(std::array::from_fn(|i| {
        (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * part).round() as u8
    }))
}

impl Ui {
    /// The head that whispers, left of the teacher's name.
    pub(super) fn whispering_head(&mut self, [right, y]: [i32; 2]) {
        let cell = [right - 45, y, 45, 45];
        let waves = waves(self.tick);
        self.art
            .sprite(&mut self.canvas, "levelupresult", 1, waves, cell, 1.);
    }

    /// Whether the row of this slot is still on the move, in which case this
    /// paints it.
    pub(super) fn whispered_row(&mut self, slot: usize, e: &Entry, b: Box2, color: u32) -> bool {
        let look = self.whispers.look(slot, self.tick);
        if look == SETTLED {
            return false;
        }
        let [x, y, w, h] = b;
        // The gray behind the list, until the skill is there.
        self.rect([x, y, w, h], 0x6f6d6f, 255);
        // It comes from the teacher's side, beyond the edge of the list.
        let clip = [x, y, 2 * w, h];
        self.popup(
            clip,
            look.away * w as f32,
            |_| look.shown,
            |ui| {
                ui.rect([x, y, w, h], blend(0xe8e6e8, 0xffffff, look.lit), 255);
                ui.rules([x + 6, y, w - 12], h, 1);
                ui.column_row(e, b, false, blend(color, 0x55f51c, look.lit), true);
                if look.lit > 0. {
                    let alpha = (look.lit * 190.) as u8;
                    ui.rect(glass::column_icon(b), 0x7cf02a, alpha);
                    ui.rect(glass::column_plate(b), 0x66e01a, alpha);
                }
            },
        );
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::Lesson;

    fn lesson(phase: u32, ids: [u32; 4]) -> View {
        let e = |id: u32| Entry {
            rank: 0,
            name: "Agi".into(),
            icon: None,
            detail: "3 MP".into(),
            id: (id != 0).then_some(id),
        };
        View::Lesson(Lesson {
            teacher: "Gryphon".into(),
            pupil: "Flynn".into(),
            offered: vec![e(7), e(8)],
            staged: ids.map(e).into(),
            source: 0,
            dest: 2,
            stage: 17,
            phase,
            keys: vec![],
            answers: None,
            help: Default::default(),
            future: vec![],
            learning: false,
            capacity: 4,
            changed: 0,
            boosted: 0,
            blocked: 0,
        })
    }

    #[test]
    fn a_taught_skill_comes_over_lights_up_and_settles() {
        let mut w = Whispers::default();
        w.sample(&lesson(3, [1, 2, 3, 0]), 10);
        assert_eq!(w.look(2, 10), SETTLED);
        let after = lesson(4, [1, 2, 7, 0]);
        let looks: Vec<_> = (11..60)
            .map(|t| {
                let repaint = w.sample(&after, t);
                assert!(repaint || t > 48, "{t}");
                assert_eq!(w.look(1, t), SETTLED);
                w.look(2, t)
            })
            .collect();
        // The slot is empty at first, and then never moves back.
        assert_eq!((looks[0].away, looks[0].shown), (1., 0.));
        assert!(looks[..21].windows(2).all(|l| l[1].away <= l[0].away));
        assert_eq!((looks[20].away, looks[20].shown), (0., 1.));
        assert!(looks[27].lit == 1.);
        assert_eq!(looks[37], SETTLED);
    }

    #[test]
    fn an_undone_choice_dims_and_opening_the_page_moves_nothing() {
        let mut w = Whispers::default();
        w.sample(&lesson(2, [1, 2, 7, 0]), 1);
        assert_eq!(w.look(2, 1), SETTLED);
        w.sample(&lesson(2, [1, 2, 3, 0]), 2);
        let look = w.look(2, 4);
        assert!(look.away == 0. && look.lit == 0. && look.shown < 0.65);
        assert_eq!(w.look(2, 12), SETTLED);
        // Nor does leaving it and coming back.
        assert!(w.sample(&View::Hidden, 5));
        w.sample(&lesson(2, [4, 5, 6, 0]), 6);
        assert_eq!(w.look(0, 6), SETTLED);
    }

    #[test]
    fn the_head_sends_up_to_three_waves() {
        let seen: Vec<_> = (0..82).map(waves).collect();
        assert_eq!([0, 39, 40, 54, 68, 81].map(|t| seen[t]), [0, 0, 1, 2, 3, 3]);
        assert_eq!(waves(82), 0);
    }
}
