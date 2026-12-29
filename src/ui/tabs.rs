//! A demon's tabs change as they do on the lower screen: the old one leaves
//! to one side and the next one follows it, over a backdrop that stays. The
//! box of help empties, and the new keys come up one after another.
use super::*;
use crate::status::{Content, Status};

/// Ticks for the old one to leave, at an even pace.
const OUT: u64 = 8;
/// Ticks for the next one to come in, slower and slower.
const IN: u64 = 20;
/// The sheet from its heading down to the box of help.
const BODY: Box2 = [0, 216, 520, 396];

struct Change {
    from: Status,
    back: bool,
    since: u64,
    /// When the next one's keys began to come up.
    risen: Option<u64>,
}

/// Ticks after which the last of them is up.
const RISE: u64 = 19;

impl Change {
    /// When the next one sets out. To the left it does not wait for the old
    /// one to be gone.
    fn enters(&self) -> u64 {
        if self.back {
            2
        } else {
            OUT
        }
    }

    fn end(&self) -> u64 {
        self.enters() + IN
    }

    /// How far each is to the right of its place, in sheets, if it shows.
    fn places(&self, passed: u64) -> [Option<f32>; 2] {
        let side = if self.back { 1. } else { -1. };
        let old = (passed < OUT).then(|| side * passed as f32 / OUT as f32);
        let new = passed.checked_sub(self.enters()).map(|t| {
            let rest = 1. - (t as f32 / IN as f32).min(1.);
            -side * rest * rest
        });
        [old, new]
    }
}

#[derive(Default)]
pub(super) struct Tabs {
    change: Option<Change>,
    turning: bool,
    /// Those of the tab on show, which the game takes away at once.
    keys: Vec<Action>,
    /// The cards as they were left, for the way back.
    cards: Option<Status>,
}

impl Tabs {
    /// Pass every tick. True while there is a step to repaint.
    pub(super) fn sample(&mut self, view: &View, tick: u64) -> bool {
        let View::Status(v) = view else {
            let was = self.change.is_some();
            *self = Self::default();
            return was;
        };
        let begins = v.turn.is_some() && !self.turning;
        self.turning = v.turn.is_some();
        if let (true, Some(turn)) = (begins, &v.turn) {
            if matches!(v.content, Content::Roster { .. }) {
                self.cards = Some(v.clone());
            }
            self.change = Some(Change {
                from: Status {
                    turn: None,
                    keys: std::mem::take(&mut self.keys),
                    ..v.clone()
                },
                back: turn.back,
                since: tick,
                risen: None,
            });
            return true;
        }
        if v.turn.is_none() && !v.keys.is_empty() {
            self.keys.clone_from(&v.keys);
        }
        let Some(change) = &mut self.change else {
            return false;
        };
        let passed = tick.saturating_sub(change.since);
        let next = v.turn.as_ref().map_or(Some(v), |t| t.to.as_deref());
        // The game has the old ones a little longer.
        if passed >= change.enters() + 2
            && next.is_some_and(|v| !v.keys.is_empty() && v.keys != change.from.keys)
        {
            change.risen.get_or_insert(tick);
        }
        let up = change
            .risen
            .map_or(v.turn.is_none(), |since| tick >= since + RISE);
        if passed >= change.end() && up && v.turn.is_none() {
            self.change = None;
            return true;
        }
        passed <= change.end() || !up
    }
}

/// The sheet without the row the cursor is on, which it leaves for the way.
fn plain(v: &Status) -> Status {
    Status {
        row: match v.content {
            Content::Skills { .. } | Content::Equipment(_) => usize::MAX,
            _ => v.row,
        },
        ..v.clone()
    }
}

/// The game forgets the cursor on the cards, and what it says of the one
/// there, until they are back in their place.
fn remember(page: &mut Status, cards: Option<&Status>) {
    let Some(cards) = cards else { return };
    if let (Content::Roster { grid, .. }, Content::Roster { grid: was, .. }) =
        (&mut page.content, &cards.content)
    {
        if grid.selected.is_none() && grid.order == was.order {
            grid.selected = was.selected;
            grid.source = was.source;
        }
        if page.help.iter().all(String::is_empty) {
            page.help.clone_from(&cards.help);
        }
    }
}

impl Ui {
    /// Paint a sheet that is changing. False if it is not.
    pub(super) fn turn_tabs(&mut self, v: &Status) -> bool {
        let Some(change) = self.tabs.change.take() else {
            return false;
        };
        let passed = self.tick.saturating_sub(change.since);
        let next = match &v.turn {
            Some(turn) => turn.to.as_deref(),
            None => Some(v),
        };
        let next = next.cloned().map(|mut page| {
            remember(&mut page, self.tabs.cards.as_ref());
            page
        });
        let next = next.as_ref();
        let there = v.turn.is_none() && passed >= change.end();
        let [old, new] = change.places(passed);
        self.page(glass::SHEET);
        let first = self.hits.len();
        for (page, at) in [(Some(&change.from), old), (next, new)] {
            self.hits.truncate(first);
            let (Some(page), Some(at)) = (page, at) else {
                continue;
            };
            let mut clip = BODY;
            if matches!(page.content, Content::Profile { .. }) {
                // It has no box below it.
                clip[3] += 30;
            }
            let right = at * BODY[2] as f32;
            let page = if there { page.clone() } else { plain(page) };
            self.popup(clip, right, |_| 1., |ui| ui.status_body(&page));
        }
        if !there {
            self.edge = None;
        }
        // The box and the keys keep their place.
        let coming = passed >= change.enters();
        let below = if coming { next } else { Some(&change.from) };
        if let Some(page) = below {
            let sheet = !matches!(page.content, Content::Roster { .. });
            let empty = Default::default();
            // Only of the cards does the game say something on the way.
            let help = if coming && (!sheet || there) {
                &page.help
            } else {
                &empty
            };
            let bare = |v: &Status| matches!(v.content, Content::Profile { .. });
            if !bare(page) && !(old.is_some() && bare(&change.from)) {
                self.footer_box(520, sheet, help);
            }
            let risen = change.risen.map_or(0., |t| (self.tick - t) as f32);
            self.key_rise = coming.then_some(risen);
            // Soft where they come from: the screen goes on below the page.
            let left = if coming {
                (1. - risen / RISE as f32).clamp(0., 1.)
            } else {
                0.
            };
            let shown = |y: f32| 1. - left * (1. - ((720. - y) / 20.).clamp(0., 1.));
            if !coming || change.risen.is_some() {
                self.popup([0, 672, 520, 48], 0., shown, |ui| {
                    ui.footer_keys(520, &page.keys)
                });
            }
            self.key_rise = None;
        } else {
            self.footer_box(520, false, &Default::default());
        }
        // Nothing takes a click until the game does.
        if v.turn.is_some() {
            self.hits.truncate(first);
        }
        self.tabs.change = Some(change);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::Turn;

    fn skills(tag: &'static str, keys: &[Action]) -> Status {
        let entry = |name: &str| crate::battle::Entry {
            name: name.into(),
            id: Some(1),
            icon: None,
            rank: 0,
            detail: "5 MP".into(),
        };
        Status {
            tag,
            name: "Angel".into(),
            keys: keys.to_vec(),
            help: ["Weak Force attack".into(), String::new()],
            row: 0,
            content: Content::Skills {
                inherited: 0,
                entries: vec![entry("Zan"), entry("Zio")],
                future: None,
            },
            turn: None,
        }
    }

    fn profile(keys: &[Action]) -> Status {
        Status {
            tag: "status_profile",
            content: Content::Profile {
                alignment: "LAW",
                lines: vec!["A messenger.".into()],
                total: 1,
            },
            help: Default::default(),
            ..skills("", keys)
        }
    }

    fn show(ui: &mut Ui, page: &Status, tick: u64) {
        let view = View::Status(page.clone());
        let changed = ui.tabs.sample(&view, tick);
        ui.animation[0] |= changed;
        ui.update(&view, tick, None);
    }

    #[test]
    fn each_tab_leaves_and_comes_from_the_side_of_its_key() {
        for back in [false, true] {
            let change = Change {
                from: profile(&[]),
                back,
                since: 0,
                risen: None,
            };
            let side = if back { 1. } else { -1. };
            assert_eq!(change.places(0)[0], Some(0.));
            assert_eq!(change.places(4)[0], Some(side * 0.5));
            assert_eq!(change.places(OUT)[0], None);
            let start = change.enters();
            assert_eq!(change.places(start - 1)[1], None);
            assert_eq!(change.places(start)[1], Some(-side));
            assert_eq!(change.places(change.end())[1].map(f32::abs), Some(0.));
            for t in start..change.end() {
                let [a, b] = [t, t + 1].map(|t| change.places(t)[1].unwrap().abs());
                assert!(b < a);
            }
        }
    }

    #[test]
    fn a_change_of_tabs_ends_as_the_page_itself() {
        let old = [Action(Pad::L, "All"), Action(Pad::R, "Profile")];
        let new = [Action(Pad::L, "Skill"), Action(Pad::R, "All")];
        for back in [false, true] {
            let mut ui = Ui::new(None, 5. / 3.).unwrap();
            let page = skills("status_skills", &old);
            for tick in 1..=3 {
                show(&mut ui, &page, tick);
            }
            let mut held = Status {
                tag: "status_transition",
                keys: vec![],
                turn: Some(Turn { back, to: None }),
                ..page.clone()
            };
            let mut seen = vec![ui.layer().data().to_vec()];
            for tick in 4..30 {
                if tick >= 12 {
                    held.turn.as_mut().unwrap().to = Some(Box::new(profile(&new)));
                }
                show(&mut ui, &held, tick);
                assert!(ui.hits.is_empty(), "tick {tick}");
                seen.push(ui.layer().data().to_vec());
            }
            // It moves on every tick of the way.
            let still = seen.windows(2).filter(|w| w[0] == w[1]).count();
            assert!(still < 6, "{still}");
            for tick in 30..80 {
                show(&mut ui, &profile(&new), tick);
            }
            assert!(ui.tabs.change.is_none());
            let mut fresh = Ui::new(None, 5. / 3.).unwrap();
            show(&mut fresh, &profile(&new), 80);
            assert!(ui.layer().data() == fresh.layer().data());
            assert_eq!(ui.hits, fresh.hits);
        }
    }
}
