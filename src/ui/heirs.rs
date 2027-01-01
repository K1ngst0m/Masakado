//! What moves as a skill is picked for the demon to be, or given back, in the
//! steps of the lower screen. The lists stay where they are: the skill comes
//! over from the right, or fades while the ones below it close up. Dots between
//! the lists point the way all the time.
use super::*;
use crate::mido::Page;

/// The game's phases for it.
const PICKS: u32 = 16;
/// By the key to go back, which undoes the last one. In between is the one for
/// a skill picked again.
const UNDOES: u32 = 18;
/// What the light adds to a row at its brightest.
const LIGHT: [f32; 3] = [90., 178., 24.];

#[derive(Default)]
pub(super) struct Heirs {
    /// The phase, and when it began.
    phase: Option<(u32, u64)>,
    dots: u64,
}

/// How one of the slots is on the move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Moves {
    /// How far the skill still has to come, in widths of the list, how much
    /// of it shows, and how brightly it is lit.
    Comes {
        slot: usize,
        away: f32,
        shown: f32,
        lit: f32,
    },
    /// How far it is gone, and the ones below are up.
    Goes { slot: usize, gone: f32 },
    /// It has yet to begin.
    Waits,
}

/// The slot of the skill the cursor is at, or of the last one.
fn slot(v: &Page) -> Option<usize> {
    if v.phase == UNDOES {
        return v.staged.len().checked_sub(1);
    }
    let picked = v.candidates.get(v.row)?.id;
    v.staged.iter().position(|e| e.id == picked)
}

impl Heirs {
    /// Pass every tick. True while there is a step to repaint.
    pub(super) fn sample(&mut self, view: &View, tick: u64) -> bool {
        let phase = match view {
            View::Mido(v) if v.tag == "fusion_inherit" => Some(v.phase),
            _ => None,
        };
        let Some(phase) = phase else {
            return std::mem::take(self).phase.is_some();
        };
        let begins = self.phase.is_none_or(|(was, _)| was != phase);
        if begins {
            self.phase = Some((phase, tick));
        }
        let dots = self.step(tick);
        let steps = std::mem::replace(&mut self.dots, dots) != dots;
        begins || steps || matches!(phase, PICKS..=UNDOES)
    }

    /// How far to the left the dots are. They begin anew with each phase.
    fn step(&self, tick: u64) -> u64 {
        let since = self.phase.map_or(0, |(_, since)| since);
        (tick.saturating_sub(since) + 2) / 8 % 3
    }

    pub(super) fn moves(&self, v: &Page, tick: u64) -> Option<Moves> {
        let (phase, since) = self.phase.filter(|(phase, _)| *phase == v.phase)?;
        if !matches!(phase, PICKS..=UNDOES) {
            return None;
        }
        let t = tick.saturating_sub(since) as f32;
        let along = |from: f32, to: f32| ((t - from) / (to - from)).clamp(0., 1.);
        Some(match slot(v) {
            None => Moves::Waits,
            Some(slot) if phase == PICKS => Moves::Comes {
                slot,
                away: 1. - along(6., 18.),
                shown: along(4., 18.).powf(1.6),
                lit: along(11., 26.) * (1. - along(28., 35.4)),
            },
            Some(slot) => Moves::Goes {
                slot,
                gone: along(-1., 9.),
            },
        })
    }
}

impl Ui {
    /// The dots that point from one list to the other, around a spot.
    pub(super) fn pointing_dots(&mut self, [x, y]: [i32; 2]) {
        // Two thirds larger than on the lower screen, as are the lists. What
        // shines around them takes a third of the picture on each side.
        let left = x - 12 - self.heirs.step(self.tick) as i32 * 2;
        let b = [left, y - 19, 29, 39];
        self.art.sprite(&mut self.canvas, "fusion", 0, 365, b, 1.);
    }

    /// One slot of the skills to hand down, `up` from its place.
    fn heir_row(&mut self, v: &Page, i: usize, [top, step]: [i32; 2], up: i32) {
        let y = top + i as i32 * step - up;
        self.row_plate([0, y, 244, step + 1]);
        if i == v.staged.len() {
            self.rect([0, y + 1, 243, step - 4], 0x63ca31, 255);
        }
        if let Some(e) = v.staged.get(i) {
            self.inherit_skill(e, [0, y, 244, step - 2], false, false);
        } else {
            self.iv_name([32, y + 4, 110, 22], 0, "- - -", 0.);
        }
    }

    /// The skills to hand down. True if the cursor is off for the moment.
    pub(super) fn heirs(&mut self, v: &Page, [top, step]: [i32; 2], visible: usize) -> bool {
        // On a page that is itself on the move they keep still.
        let still = self.canvas.shift != [0; 2];
        let moves = self.heirs.moves(v, self.tick);
        for i in 0..visible {
            let y = top + i as i32 * step;
            if i >= v.capacity {
                self.bare_plate([0, y, 244, step + 1], true);
                continue;
            }
            // Up to the other list, behind which it comes forth.
            let clip = [0, y, 268, step + 1];
            match moves.filter(|_| !still) {
                Some(Moves::Comes {
                    slot,
                    away,
                    shown,
                    lit,
                }) if slot == i => {
                    // Only the clip ends it, not the portrait's soft edge.
                    let foot = self.foot.take();
                    self.popup(
                        clip,
                        away * 250.,
                        |_| shown,
                        |ui| {
                            ui.heir_row(v, i, [top, step], 0);
                            ui.light_up([0, y + 1, 244, step - 3], lit);
                        },
                    );
                    self.foot = foot;
                }
                Some(Moves::Goes { slot, gone }) if slot == i => {
                    if gone < 1. {
                        let paint = |ui: &mut Self| ui.heir_row(v, i, [top, step], 0);
                        self.popup(clip, 0., |_| 1. - gone, paint);
                    }
                }
                Some(Moves::Goes { slot, gone }) if slot < i => {
                    let up = (gone * step as f32).round() as i32;
                    self.heir_row(v, i, [top, step], up);
                }
                _ => self.heir_row(v, i, [top, step], 0),
            }
        }
        moves.is_some()
    }

    /// Light up what is painted there already.
    fn light_up(&mut self, b: Box2, lit: f32) {
        if lit <= 0. {
            return;
        }
        let [x, y, w, h] = self.canvas.place(b);
        let (wide, tall) = (
            self.canvas.width() as i32,
            self.canvas.pixels.height() as i32,
        );
        let [l, r] = [x, x + w].map(|v| v.clamp(0, wide) as usize);
        let [t, b] = [y, y + h].map(|v| v.clamp(0, tall) as usize);
        let add = LIGHT.map(|c| (c * lit).round() as u8);
        let data = self.canvas.pixels.data_mut();
        for row in data.chunks_exact_mut(wide as usize * 4).take(b).skip(t) {
            for px in row[l * 4..r * 4].chunks_exact_mut(4) {
                let most = px[3];
                for (c, add) in px[..3].iter_mut().zip(add) {
                    *c = c.saturating_add(add).min(most);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::Entry;

    fn page(phase: u32, staged: &[u32], row: usize) -> Page {
        let e = |id: &u32| Entry {
            rank: 0,
            name: "Agi".into(),
            icon: None,
            detail: "3 MP".into(),
            id: Some(*id),
        };
        Page {
            tag: "fusion_inherit",
            phase,
            row,
            capacity: 4,
            rows: vec!["Agi".into(); 3],
            candidates: [7, 8, 9].iter().map(e).collect(),
            staged: staged.iter().map(e).collect(),
            keys: vec![Action(Pad::A, "OK")],
            ..Page::default()
        }
    }

    #[test]
    fn a_picked_skill_comes_over_lights_up_and_settles() {
        let mut h = Heirs::default();
        h.sample(&View::Mido(page(15, &[7], 1)), 8);
        assert!(!h.sample(&View::Mido(page(15, &[7], 1)), 9));
        h.sample(&View::Mido(page(16, &[7], 1)), 10);
        assert_eq!(h.moves(&page(16, &[7], 1), 10), Some(Moves::Waits));
        let v = page(16, &[7, 8], 1);
        let steps: Vec<_> = (12..48)
            .map(|t| {
                assert!(h.sample(&View::Mido(v.clone()), t));
                match h.moves(&v, t) {
                    Some(Moves::Comes {
                        slot: 1,
                        away,
                        shown,
                        lit,
                    }) => (away, shown, lit),
                    other => panic!("{other:?}"),
                }
            })
            .collect();
        assert_eq!(steps[0], (1., 0., 0.));
        assert!(steps.windows(2).all(|s| s[1].0 <= s[0].0));
        assert_eq!((steps[16].0, steps[16].1), (0., 1.));
        assert_eq!(steps[25].2, 1.);
        assert_eq!(steps[34], (0., 1., 0.));
        assert!(h.sample(&View::Mido(page(15, &[7, 8], 1)), 48));
        assert_eq!(h.moves(&page(15, &[7, 8], 1), 48), None);
    }

    #[test]
    fn the_rest_of_the_page_never_moves() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let strip = |ui: &Ui| {
            // The other list, its heading, and the slots no one has yet.
            let row = |y: u32| (280..480).map(move |x| (x, y));
            let all = row(232).chain(row(262)).chain((0..240).map(|x| (x, 430)));
            all.map(|(x, y)| ui.canvas.pixel(x, y).unwrap())
                .collect::<Vec<_>>()
        };
        for t in 1..60 {
            ui.update(&View::Mido(page(15, &[7], 0)), t, None);
        }
        let before = strip(&ui);
        assert!(before.iter().all(|p| p.alpha() != 0));
        let mut t = 60;
        for (phase, staged, ticks) in [
            (16, &[7][..], 2),
            (16, &[7, 8], 36),
            (15, &[7, 8], 20),
            (17, &[7, 8], 10),
            (15, &[7], 20),
            (18, &[7], 10),
            (15, &[], 20),
        ] {
            for _ in 0..ticks {
                ui.update(&View::Mido(page(phase, staged, 1)), t, None);
                assert_eq!(strip(&ui), before, "{phase} {t}");
                // Nothing takes a click meanwhile.
                assert_eq!(ui.hits.is_empty(), phase != 15);
                t += 1;
            }
        }
    }

    #[test]
    fn going_back_undoes_the_last_skill_wherever_the_cursor_is() {
        let mut h = Heirs::default();
        let v = page(18, &[7, 9, 8], 1);
        h.sample(&View::Mido(v.clone()), 5);
        assert!(matches!(h.moves(&v, 5), Some(Moves::Goes { slot: 2, .. })));
        assert_eq!(h.moves(&page(18, &[], 1), 5), Some(Moves::Waits));
    }

    #[test]
    fn the_dots_step_to_the_left_and_begin_anew_with_a_pick() {
        let mut h = Heirs::default();
        let mut run = |phase, ticks: std::ops::Range<u64>| {
            ticks
                .map(|t| {
                    let was = h.dots;
                    let paint = h.sample(&View::Mido(page(phase, &[7], 1)), t);
                    assert!(paint || h.dots == was);
                    h.step(t)
                })
                .collect::<Vec<_>>()
        };
        let idle = run(15, 100..150);
        assert_eq!(idle[..6], [0; 6]);
        assert_eq!(idle[6..30], [[1; 8], [2; 8], [0; 8]].concat());
        assert_eq!(run(16, 150..157), [0, 0, 0, 0, 0, 0, 1]);
    }

    #[test]
    fn the_ones_below_a_returned_skill_close_up() {
        let mut h = Heirs::default();
        let v = page(17, &[7, 8], 0);
        let gone: Vec<_> = (0..10)
            .map(|t| {
                h.sample(&View::Mido(v.clone()), t);
                match h.moves(&v, t) {
                    Some(Moves::Goes { slot: 0, gone }) => gone,
                    other => panic!("{other:?}"),
                }
            })
            .collect();
        assert!(gone[0] > 0. && gone.windows(2).all(|g| g[1] > g[0]));
        assert_eq!(gone[9], 1.);
    }
}
