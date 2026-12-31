//! A demon's tabs change as they do on the lower screen: the old one leaves
//! to one side and the next one follows it, over a backdrop that stays. The
//! box of help empties, and the new keys come up one after another.
use super::*;
use crate::camp::Skills;
use crate::status::{Content, Status};

/// Ticks for the old one to leave, at an even pace.
const OUT: u64 = 8;
/// Ticks for the next one to come in, slower and slower.
const IN: u64 = 20;
/// The sheet from its heading down to the box of help.
const BODY: Box2 = [0, 216, 520, 396];

struct Change<T = Status> {
    from: T,
    /// The next one as it was last there. The game goes without it for a
    /// moment before it takes over.
    seen: Option<T>,
    back: bool,
    since: u64,
    /// Ticks until the next one sets out.
    enters: u64,
    /// When the next one's keys began to come up.
    risen: Option<u64>,
}

/// Ticks after which the last of them is up.
const RISE: u64 = 19;

/// To the left the next tab does not wait for the old one to be gone.
fn enters(back: bool) -> u64 {
    if back {
        2
    } else {
        OUT
    }
}

impl<T> Change<T> {
    fn end(&self) -> u64 {
        self.enters + IN
    }

    /// How far each is to the right of its place, in sheets, if it shows.
    fn places(&self, passed: u64) -> [Option<f32>; 2] {
        let side = if self.back { 1. } else { -1. };
        let old = (passed < OUT).then(|| side * passed as f32 / OUT as f32);
        let new = passed.checked_sub(self.enters).map(|t| {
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
    /// The skills of one demon, and those of all of them.
    skills: Option<Change<Skills>>,
    /// The last press of L or R, and whether it was L.
    pressed: Option<(u64, bool)>,
    held: Pad,
}

/// Ticks from the press of a key until the game takes the page's keys away.
const NOTICE: u64 = 8;
/// Ticks the page then stands without its cursor.
const STILL: u64 = 3;

impl Tabs {
    pub(super) fn changing(&self) -> bool {
        self.change.is_some()
    }

    /// Pass every tick. True while there is a step to repaint.
    pub(super) fn sample(&mut self, view: &View, tick: u64) -> bool {
        let cards;
        let v = match view {
            View::Status(v) => v,
            // The cards are on their way back to whom something is used on.
            View::Camp(c) if is_tab(c) && self.change.is_some() => {
                cards = Status::recipients(c);
                &cards
            }
            View::Camp(c) if is_tab(c) => {
                let was = self.skills.take().is_some();
                self.turning = false;
                if !c.keys.is_empty() {
                    self.keys.clone_from(&c.keys);
                }
                return was;
            }
            View::Skills(v) => return self.sample_skills(v, tick),
            _ => {
                let was = self.change.is_some() || self.skills.is_some();
                *self = Self {
                    pressed: self.pressed,
                    held: self.held,
                    ..Self::default()
                };
                return was;
            }
        };
        self.skills = None;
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
                seen: None,
                back: turn.back,
                since: tick,
                enters: enters(turn.back),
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
        if let Some(next) = next {
            let mut next = next.clone();
            next.keep_keys(change.seen.as_ref());
            change.seen = Some(next);
        }
        let next = change.seen.as_ref();
        // The game has the old ones a little longer.
        if passed >= change.enters + 2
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

    /// Both keys of the Skill page say the same, so only the one pressed
    /// tells the side.
    pub(super) fn press(&mut self, tick: u64, buttons: Pad) {
        let new = buttons & !self.held & (Pad::L | Pad::R);
        self.held = buttons;
        if !new.is_empty() {
            self.pressed = Some((tick, new.contains(Pad::L)));
        }
    }

    fn sample_skills(&mut self, v: &Skills, tick: u64) -> bool {
        self.change = None;
        let begins = v.keys.is_empty() && !self.turning && !self.keys.is_empty();
        self.turning = v.keys.is_empty();
        let pressed = self
            .pressed
            .filter(|(since, _)| begins && v.sort.is_none() && tick - since <= NOTICE);
        if let Some((_, back)) = pressed {
            self.skills = Some(Change {
                from: Skills {
                    keys: std::mem::take(&mut self.keys),
                    ..v.clone()
                },
                seen: None,
                back,
                since: tick + STILL,
                // The list of all takes the game a moment to leave.
                enters: if v.have { enters(true) } else { OUT },
                risen: None,
            });
            return true;
        }
        if !v.keys.is_empty() {
            self.keys.clone_from(&v.keys);
        }
        let Some(change) = &mut self.skills else {
            return false;
        };
        let there = v.have != change.from.have;
        let passed = tick.saturating_sub(change.since);
        if passed >= change.enters + 2 && there && !v.keys.is_empty() {
            change.risen.get_or_insert(tick);
        }
        let up = change.risen.is_some_and(|since| tick >= since + RISE);
        // The game may think better of it.
        let stays = !there && !v.keys.is_empty();
        if stays || passed >= change.end() && up {
            self.skills = None;
        }
        true
    }
}

impl Status {
    /// The game can be without them for a moment as a tab takes over.
    fn keep_keys(&mut self, seen: Option<&Self>) {
        if let Some(seen) = seen.filter(|_| self.keys.is_empty()) {
            self.keys.clone_from(&seen.keys);
        }
    }
}

/// Whom to use something on is one of the tabs, too.
pub(super) fn is_tab(c: &crate::camp::Camp) -> bool {
    c.targeting() && c.stock.sort.is_none()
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
        let next = next.or(change.seen.as_ref()).cloned().map(|mut page| {
            remember(&mut page, self.tabs.cards.as_ref());
            page.keep_keys(change.seen.as_ref());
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
            // The light on a card waits until it is in its place.
            self.lit_cards.clear();
        }
        // The box and the keys keep their place.
        let coming = passed >= change.enters;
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
        } else {
            self.footer_box(520, false, &Default::default());
        }
        // Those of the cards stay until the cards are gone.
        let cards = matches!(change.from.content, Content::Roster { .. });
        if let (Some(since), Some(page)) = (change.risen, below) {
            self.rising_keys(&page.keys, Some((self.tick - since) as f32));
        } else if !coming || cards && passed < OUT {
            self.rising_keys(&change.from.keys, None);
        }
        // Nothing takes a click until the game does.
        if v.turn.is_some() || v.keys.is_empty() {
            self.hits.truncate(first);
        }
        self.tabs.change = Some(change);
        true
    }

    /// The keys of a sheet, some ticks after they began to come up.
    fn rising_keys(&mut self, keys: &[Action], risen: Option<f32>) {
        self.key_rise = risen;
        // Soft where they come from: the screen goes on below the page.
        let left = risen.map_or(0., |t| (1. - t / RISE as f32).clamp(0., 1.));
        let shown = |y: f32| 1. - left * (1. - ((720. - y) / 20.).clamp(0., 1.));
        self.popup([0, 672, 520, 48], 0., shown, |ui| ui.footer_keys(520, keys));
        self.key_rise = None;
    }

    /// Paint the Skill page while it goes from one demon to all, or back.
    /// False if it does not.
    pub(super) fn turn_skills(&mut self, v: &Skills) -> bool {
        let Some(change) = self.tabs.skills.take() else {
            return false;
        };
        let passed = self.tick.saturating_sub(change.since);
        let next = (v.have != change.from.have).then_some(v);
        let there = passed >= change.end();
        let [old, new] = change.places(passed);
        self.page(glass::SHEET);
        let first = self.hits.len();
        for (page, at) in [(Some(&change.from), old), (next, new)] {
            self.hits.truncate(first);
            let (Some(page), Some(at)) = (page, at) else {
                continue;
            };
            let mut page = page.clone();
            if !there {
                page.row = usize::MAX;
            }
            let right = at * BODY[2] as f32;
            self.popup(BODY, right, |_| 1., |ui| ui.skills_body(&page));
        }
        let help = next.filter(|_| there).map(Skills::said);
        if help.is_none() {
            self.edge = None;
        }
        self.footer_box(520, true, &help.unwrap_or_default());
        // The old keys stay until the game has the new ones.
        self.all_keys = true;
        match (change.risen, next) {
            (Some(since), Some(page)) => {
                self.rising_keys(&page.keys, Some((self.tick - since) as f32))
            }
            _ => self.rising_keys(&change.from.keys, None),
        }
        self.all_keys = false;
        if v.keys.is_empty() || next.is_none() {
            self.hits.truncate(first);
        }
        self.tabs.skills = Some(change);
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
                seen: None,
                back,
                since: 0,
                enters: enters(back),
                risen: None,
            };
            let side = if back { 1. } else { -1. };
            assert_eq!(change.places(0)[0], Some(0.));
            assert_eq!(change.places(4)[0], Some(side * 0.5));
            assert_eq!(change.places(OUT)[0], None);
            let start = change.enters;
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
    fn one_demons_skills_and_all_skills_slide_from_the_side_of_the_key() {
        let page = |have: bool, keys: bool| Skills {
            have,
            help: if have {
                "Weak Force attack"
            } else {
                "Heals HP"
            }
            .into(),
            keys: match (keys, have) {
                (false, _) => vec![],
                (_, true) => vec![Action(Pad::L, "All"), Action(Pad::R, "All")],
                _ => vec![Action(Pad::L, "Have"), Action(Pad::R, "Have")],
            },
            ..Default::default()
        };
        let step = |ui: &mut Ui, page: &Skills, tick: u64, pad: Pad| {
            let view = View::Skills(page.clone());
            ui.tabs.press(tick, pad);
            let changed = ui.tabs.sample(&view, tick);
            ui.animation[0] |= changed;
            ui.update(&view, tick, None);
        };
        for (have, key) in [false, true]
            .into_iter()
            .flat_map(|h| [(h, Pad::L), (h, Pad::R)])
        {
            let mut ui = Ui::new(None, 5. / 3.).unwrap();
            for tick in 1..=3 {
                step(&mut ui, &page(have, true), tick, Pad::empty());
            }
            step(&mut ui, &page(have, true), 4, key);
            step(&mut ui, &page(have, false), 8, key);
            let change = ui.tabs.skills.as_ref().unwrap();
            assert_eq!(change.back, key == Pad::L);
            assert_eq!(change.since, 8 + STILL);
            let mut seen = vec![ui.layer().data().to_vec()];
            for tick in 9..80 {
                let page = page(have ^ (tick >= 14), tick >= 30);
                step(&mut ui, &page, tick, Pad::empty());
                assert!(tick >= 30 || ui.hits.is_empty(), "tick {tick}");
                seen.push(ui.layer().data().to_vec());
            }
            assert!(ui.tabs.skills.is_none());
            // It moves on every tick of the way.
            let way = &seen[STILL as usize..26];
            assert!(way.windows(2).filter(|w| w[0] == w[1]).count() < 5);
            let mut fresh = Ui::new(None, 5. / 3.).unwrap();
            step(&mut fresh, &page(!have, true), 80, Pad::empty());
            assert!(ui.layer().data() == fresh.layer().data());
            assert_eq!(ui.hits, fresh.hits);
        }
        // Back closes the page as before, however long ago the last key was.
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        step(&mut ui, &page(true, true), 1, Pad::L);
        step(&mut ui, &page(true, true), 30, Pad::B);
        step(&mut ui, &page(true, false), 33, Pad::empty());
        assert!(ui.tabs.skills.is_none());
    }

    #[test]
    fn whom_to_use_something_on_slides_as_the_other_tabs_do() {
        let labels = |a, b| vec![Action(Pad::L, a), Action(Pad::R, b)];
        let cards = |keys: bool| {
            let mut page = crate::ui::camp::tests::recipients_fixture();
            page.keys = if keys {
                labels("Profile", "Skill")
            } else {
                vec![]
            };
            page
        };
        let sheet = |keys| Status::recipients(&cards(keys));
        let turning = |page: Status, back, to: Option<Status>| Status {
            tag: "status_transition",
            keys: vec![],
            turn: Some(Turn {
                back,
                to: to.map(Box::new),
            }),
            ..page
        };
        let step = |ui: &mut Ui, view: View, tick| {
            let changed = ui.tabs.sample(&view, tick);
            ui.animation[0] |= changed;
            ui.update(&view, tick, None);
        };
        // The box around the keys, where nothing but them ever shows.
        let keyed = |ui: &Ui| {
            let wide = ui.canvas.width() as usize * 4;
            let rows = ui.layer().data().chunks_exact(wide).skip(676).take(40);
            let light = |p: &[u8]| p[..3].iter().all(|c| *c > 240);
            rows.flat_map(|row| row[..4 * 520].chunks_exact(4))
                .filter(|p| light(p))
                .count()
        };
        let other = || profile(&labels("History", "All"));
        for back in [false, true] {
            let mut ui = Ui::new(None, 16. / 9.).unwrap();
            for tick in 1..=3 {
                step(&mut ui, View::Camp(cards(true)), tick);
            }
            let whole = keyed(&ui);
            assert!(whole > 0);
            let mut seen = vec![ui.layer().data().to_vec()];
            for tick in 4..32 {
                let to = (tick >= 14).then(other);
                step(&mut ui, View::Status(turning(sheet(false), back, to)), tick);
                assert!(ui.hits.is_empty() && ui.shines.is_none(), "tick {tick}");
                assert!(tick >= 4 + OUT || keyed(&ui) == whole, "tick {tick}");
                seen.push(ui.layer().data().to_vec());
            }
            let still = seen.windows(2).filter(|w| w[0] == w[1]).count();
            assert!(still < 6, "{still}");
            for tick in 32..90 {
                step(&mut ui, View::Status(other()), tick);
            }
            assert!(!ui.tabs.changing());
            // And back. The game has the cards again before they are in place,
            // and is without their keys for a moment.
            for tick in 90..112 {
                let to = Some(sheet(tick >= 98));
                step(&mut ui, View::Status(turning(other(), !back, to)), tick);
                assert!(ui.hits.is_empty(), "tick {tick}");
            }
            let mut last = 0;
            for tick in 112..160 {
                step(&mut ui, View::Camp(cards(tick >= 115)), tick);
                let now = keyed(&ui);
                assert!(now + 40 >= last, "tick {tick}: {last} {now}");
                last = now;
            }
            assert!(!ui.tabs.changing());
            let mut fresh = Ui::new(None, 16. / 9.).unwrap();
            step(&mut fresh, View::Camp(cards(true)), 160);
            step(&mut ui, View::Camp(cards(true)), 160);
            assert!(ui.layer().data() == fresh.layer().data());
            assert_eq!(ui.hits, fresh.hits);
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
                    // The game goes without it for two ticks before the end.
                    let to = (tick < 28).then(|| Box::new(profile(&new)));
                    held.turn.as_mut().unwrap().to = to;
                }
                show(&mut ui, &held, tick);
                assert!(ui.hits.is_empty(), "tick {tick}");
                seen.push(ui.layer().data().to_vec());
            }
            let page = |data: &Vec<u8>| data.iter().map(|&v| u64::from(v)).sum::<u64>();
            let [had, without] = [seen.len() - 3, seen.len() - 1].map(|i| page(&seen[i]));
            assert!(without > had - had / 50, "{had} {without}");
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
