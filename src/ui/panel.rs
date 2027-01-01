//! Mido's pages to the right of him take turns as they do on the lower
//! screen. One goes out to the left, the next comes in from the right, and
//! the box of help stays. What it says changes, and the new keys come up.
use super::fusion::{END, HELP, LEFT, WIDE};
use super::popup::Kind;
use super::*;
use crate::mido::Page;

/// From its place to where nothing of a page is left.
const AWAY: f32 = (1280 - LEFT + 8) as f32;
/// Ticks a page takes to leave, to come, and its keys to come up.
const GONE: u64 = 8;
const COME: u64 = 20;
const RISE: u64 = 21;
/// Before one leaves, as the lower screen first drops the cursor. His menus
/// take each other's place in five, and then the page stays.
const STAY: u64 = 4;
const MENU: u64 = 5;
/// Until the first key comes up.
const KEYS: u64 = 3;
/// How long the box waits for the next page with nothing else on show, and
/// at most.
const ALONE: u64 = 8;
const LONG: u64 = 40;

/// How far to the left one is that began to leave at `at`.
fn left(at: u64, tick: u64) -> f32 {
    tick.saturating_sub(at).min(GONE) as f32 / GONE as f32 * AWAY
}

/// How far to the right one is that began to come at `since`.
fn right(since: u64, tick: u64) -> f32 {
    rail::to_go(tick.saturating_sub(since).min(200) as i64) * AWAY / 320.
}

struct Sheet {
    /// With its last keys, which the game takes away as soon as it leaves.
    page: Page,
    since: u64,
    /// When the box says what belongs to it: once the one before is gone.
    told: u64,
    going: Option<u64>,
    /// It has taken the cursor.
    ready: bool,
}

#[derive(Default)]
pub(super) struct Panel {
    now: Option<Sheet>,
    /// The one before, and when it began to leave.
    old: Option<(u64, Page)>,
    /// What the box said before, if it was there already.
    before: Option<([String; 2], Vec<Action>)>,
    /// When the box itself leaves.
    foot: Option<u64>,
    /// Since when there is no page, and since when nothing at all.
    none: Option<u64>,
    bare: Option<u64>,
    /// The game still has the keys, so another page follows.
    follows: bool,
    moving: bool,
    tick: u64,
}

impl Panel {
    /// Pass every tick. True while there is a step to repaint.
    pub(super) fn sample(&mut self, view: &View, tick: u64) -> bool {
        if tick < self.tick {
            *self = Self::default();
        }
        self.tick = tick;
        match view {
            View::Mido(v) if Kind::mido(v) != Kind::Other => self.show(v, tick),
            _ => self.miss(view, tick),
        }
        let moving = self.moves(tick);
        std::mem::replace(&mut self.moving, moving) || moving
    }

    fn show(&mut self, v: &Page, tick: u64) {
        // One that comes after a gap is new, though it may be the same.
        let missed = self.none.take().is_some();
        self.bare = None;
        let leaves = |n: &Sheet| v.phase == 33 || v.phase == 31 && n.ready;
        let kind = Kind::mido(v);
        let same = |n: &&mut Sheet| {
            let moved = n.going.is_some_and(|at| tick > at);
            Kind::mido(&n.page) == kind && (!moved || !missed && leaves(n))
        };
        if let Some(n) = self.now.as_mut().filter(same) {
            let wait = if v.phase == 33 { STAY } else { MENU };
            n.going = leaves(n).then(|| n.going.unwrap_or(tick + wait));
            n.ready |= !v.keys.is_empty();
            let keys = std::mem::take(&mut n.page.keys);
            n.page = v.clone();
            if v.keys.is_empty() && v.transitioning() {
                n.page.keys = keys;
            }
            // The next one is beside the portrait, with a box of its own.
            self.foot = n.going.filter(|_| v.phase == 33);
            self.follows = v.phase == 31;
            return;
        }
        let old = self.now.take();
        let stands = self.foot.is_none_or(|at| tick <= at);
        self.before = old
            .as_ref()
            .filter(|_| stands)
            .map(|n| (n.page.help.clone(), n.page.keys.clone()));
        self.old = old
            .map(|n| (n.going.unwrap_or(tick + STAY), n.page))
            .filter(|(at, _)| tick < at + GONE);
        // The list of topics follows closer.
        let lead = if kind == Kind::Topics { 0 } else { GONE / 2 };
        let after = |wait| {
            self.old
                .as_ref()
                .map_or(tick, |(at, _)| tick.max(at + wait))
        };
        let (since, told) = (after(lead), after(GONE));
        self.now = Some(Sheet {
            page: v.clone(),
            since,
            told,
            going: None,
            ready: !v.keys.is_empty(),
        });
        self.foot = None;
        self.follows = false;
    }

    fn miss(&mut self, view: &View, tick: u64) {
        self.old = None;
        let Some(n) = &mut self.now else { return };
        let at = *n.going.get_or_insert(tick + STAY);
        let none = *self.none.get_or_insert(tick);
        let spoken = |a: &Action| matches!(a.1, "Next" | "Skip");
        // The Compendium has a box of its own.
        let book = n.page.tag == "compendium_method";
        let leaves = match view {
            _ if book => true,
            View::Actions(a) if !a.iter().any(spoken) => {
                self.follows = true;
                self.bare = None;
                tick > none + LONG
            }
            View::Hidden if self.follows => {
                tick > *self.bare.get_or_insert(tick) + ALONE || tick > none + LONG
            }
            _ => true,
        };
        if leaves {
            self.foot.get_or_insert(tick.max(at));
        }
        let gone = |at: u64| tick >= at + GONE;
        if gone(at) && self.foot.is_some_and(gone) {
            self.now = None;
            self.foot = None;
        }
    }

    fn moves(&self, tick: u64) -> bool {
        let leaves = |at: u64| (at..=at + GONE).contains(&tick);
        let Some(n) = &self.now else { return false };
        tick <= n.since + COME
            || tick <= n.told + KEYS + RISE
            || n.going.is_some_and(leaves)
            || self.foot.is_some_and(leaves)
    }

    /// Whether all of it is in its place.
    pub(super) fn settled(&self) -> bool {
        !self.moving
    }

    /// Whether a part of it is still there without its page.
    pub(super) fn shows(&self) -> bool {
        self.now.is_some()
    }
}

impl Ui {
    /// Paint one of his pages, and what is left of the one before.
    pub(super) fn mido_panel(&mut self, v: &Page) {
        let mut panel = std::mem::take(&mut self.panel_turn);
        let tick = self.tick;
        let current = panel.now.as_ref();
        let Some(n) = current.filter(|n| Kind::mido(&n.page) == Kind::mido(v)) else {
            // A still picture was never sampled.
            self.mido_body(v, true);
            self.mido_foot(v, &v.help, &v.keys);
            self.panel_turn = panel;
            return;
        };
        if let Some((at, old)) = &panel.old {
            let way = left(*at, tick);
            if way < AWAY {
                self.slid(-way, |ui| ui.mido_body(old, tick <= *at));
            }
        }
        self.hits.clear();
        let gone = n.going.map_or(0., |at| left(at, tick));
        let way = if gone > 0. {
            -gone
        } else {
            right(n.since, tick)
        };
        // On its own the box moves with the page.
        let along = match gone > 0. {
            true => panel.foot.is_some(),
            false => panel.before.is_none(),
        };
        // A list has its cursor as soon as it is in its place. In his menu
        // each button sees to that.
        let lit = gone == 0. && (way == 0. || Kind::mido(v) == Kind::Lobby);
        let keys = &n.page.keys;
        self.slid(way, |ui| {
            ui.mido_body(v, lit);
            if along {
                ui.mido_foot(v, &v.help, keys);
            }
        });
        if !along {
            match &panel.before {
                Some((help, keys)) if tick < n.told => self.mido_foot(v, help, keys),
                Some(_) => {
                    let risen = tick as f32 - (n.told + KEYS) as f32;
                    self.key_rise = Some(risen).filter(|risen| *risen < RISE as f32);
                    self.mido_foot(v, &v.help, keys);
                    self.key_rise = None;
                }
                None => self.mido_foot(v, &v.help, keys),
            }
        }
        if v.transitioning() {
            self.hits.clear();
        }
        // On its way the light would be left behind.
        if panel.moving {
            self.edge = None;
        }
        panel.tick = tick;
        self.panel_turn = panel;
    }

    /// What is left of it once the game has gone on.
    pub(super) fn mido_rest(&mut self) {
        let panel = std::mem::take(&mut self.panel_turn);
        if let Some(n) = &panel.now {
            let tick = self.tick;
            let page = n.going.map_or(0., |at| left(at, tick));
            let foot = panel.foot.map_or(0., |at| left(at, tick));
            if page < AWAY {
                self.slid(-page, |ui| ui.mido_body(&n.page, page == 0.));
            }
            if foot < AWAY {
                self.slid(-foot, |ui| {
                    ui.mido_foot(&n.page, &n.page.help, &n.page.keys)
                });
            }
            self.hits.clear();
            self.edge = None;
        }
        self.panel_turn = panel;
    }

    /// Paint some of it to the right of its place. Its sides are where the
    /// lower screen would end.
    fn slid(&mut self, right: f32, paint: impl FnOnce(&mut Self)) {
        let clip = [LEFT - 8, 0, 1280 - LEFT + 8, END + HELP + 50];
        self.popup(clip, right, |_| 1., paint);
    }

    /// The box of help and the keys, at the one place they have.
    pub(super) fn mido_foot(&mut self, v: &Page, help: &[String; 2], keys: &[Action]) {
        self.panel_help(help);
        if v.speech().is_some() {
            return self.actions_at(keys, 1258, END + HELP + 4);
        }
        let y = END + HELP + 4;
        let Some(risen) = self.key_rise else {
            return self.border_keys([LEFT, y, WIDE + 3], keys, Slots::All);
        };
        // Soft where they come from: the picture goes on below them.
        let soft = (1. - risen / RISE as f32).clamp(0., 1.);
        let end = (y + 42) as f32;
        let shown = |y: f32| 1. - soft * (1. - ((end - y) / 20.).clamp(0., 1.));
        self.popup([LEFT - 8, y, WIDE + 22, 42], 0., shown, |ui| {
            ui.border_keys([LEFT, y, WIDE + 3], keys, Slots::All);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(tag: &'static str, phase: u32, keys: bool) -> View {
        View::Mido(Page {
            tag,
            phase,
            rows: vec!["Search".into(), "Special".into()],
            keys: if keys {
                vec![Action(Pad::B, "Back"), Action(Pad::A, "OK")]
            } else {
                vec![]
            },
            ..Default::default()
        })
    }

    /// Where the page and the box are, and the page before.
    fn at(p: &Panel, tick: u64) -> (f32, f32, Option<f32>) {
        let n = p.now.as_ref().unwrap();
        let gone = n.going.map_or(0., |at| left(at, tick));
        (
            right(n.since, tick) - gone,
            p.foot.map_or(0., |at| left(at, tick)),
            p.old.as_ref().map(|(at, _)| -left(*at, tick)),
        )
    }

    #[test]
    fn his_lists_leave_and_come_as_on_the_lower_screen() {
        let mut p = Panel::default();
        for tick in 100..140 {
            p.sample(&page("fusion_method", 2, true), tick);
        }
        assert!(p.settled());
        assert_eq!(at(&p, 139), (0., 0., None));
        // The game takes the keys, and the list is there seven ticks later.
        for tick in 140..147 {
            p.sample(&page("fusion_method", 31, false), tick);
        }
        assert!(at(&p, 145).0 == 0. && at(&p, 146).0 < 0.);
        assert_eq!(p.now.as_ref().unwrap().page.keys.len(), 2);
        for tick in 147..200 {
            p.sample(&page("fusion_result", 26, true), tick);
            let (now, foot, old) = at(&p, tick);
            // They never cover each other, and the box stays.
            assert!(old.is_none_or(|old| old + AWAY <= now + 1.), "{tick}");
            assert_eq!(foot, 0.);
        }
        assert!(p.settled() && p.before.is_some());
        assert_eq!(at(&p, 199).0, 0.);
        // By then the one before had gone.
        assert_eq!(p.now.as_ref().unwrap().told, 145 + GONE);
    }

    #[test]
    fn his_menus_take_each_others_place_without_a_step() {
        let mut p = Panel::default();
        for tick in 100..140 {
            p.sample(&page("mido", 2, true), tick);
        }
        for tick in 140..180 {
            let view = match tick {
                ..144 => page("mido", 31, false),
                _ => page("fusion_method", 2, true),
            };
            p.sample(&view, tick);
            assert_eq!(at(&p, tick), (0., 0., None), "{tick}");
        }
    }

    #[test]
    fn the_box_waits_for_the_next_page_but_not_for_long() {
        let back = View::Actions(vec![Action(Pad::B, "Back")]);
        let start = || {
            let mut p = Panel::default();
            for tick in 100..140 {
                p.sample(&page("fusion_conditions", 5, true), tick);
            }
            p
        };
        let mut p = start();
        for tick in 140..174 {
            p.sample(if tick < 170 { &back } else { &View::Hidden }, tick);
            assert_eq!(at(&p, tick).1, 0.);
        }
        p.sample(&page("fusion_method", 31, false), 174);
        assert!(p.before.is_some() && p.old.is_none());
        // Nothing follows: all of it goes at once.
        let mut p = start();
        for tick in 140..152 {
            p.sample(&View::Hidden, tick);
            let (page, foot, _) = at(&p, tick);
            assert_eq!(page, -foot);
        }
        p.sample(&View::Hidden, 152);
        assert!(!p.shows());
        // Nor does it wait forever.
        let mut p = start();
        for tick in 140..200 {
            p.sample(&back, tick);
        }
        assert!(!p.shows());
    }

    #[test]
    fn a_page_on_its_way_is_as_solid_as_in_its_place() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        let mut step = |view: &View, tick| {
            ui.animation[0] |= ui.panel_turn.sample(view, tick);
            ui.update(view, tick, None);
            let row = |y: u32| {
                (800..1280)
                    .map(|x| ui.layer().pixel(x, y).unwrap().alpha())
                    .collect::<Vec<_>>()
            };
            // The title, and the box of help.
            [row(30), row(END as u32 + 30)]
        };
        for tick in 1..40 {
            step(&page("fusion_method", 2, true), tick);
        }
        let rest = step(&page("fusion_method", 2, true), 40);
        for tick in 41..80 {
            let [title, help] = step(&page("fusion_conditions", 5, true), tick);
            assert!(title.iter().all(|a| matches!(a, 0 | 255)), "{tick}");
            // Nothing of it lies on him.
            assert!(title[..(LEFT - 808) as usize].iter().all(|a| *a == 0));
            assert!(help == rest[1], "{tick}");
        }
    }
}
