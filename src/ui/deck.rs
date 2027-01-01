//! What a battle has at the right, over its keys: the commands with their
//! help, or the move that is about to be made. As a menu of ours opens, the
//! buttons come in from the right as on the lower screen, and nothing moves
//! when a turn is passed on. Whatever else takes its place has to wait until
//! the old one is out of the way, as there is no second screen for it.
use super::*;
use crate::battle::Battle;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) enum Kind {
    #[default]
    None,
    /// The commands, also below a list on the cards.
    Menu,
    /// A list in their place, with the other style.
    List,
    /// The chosen move, while it looks for a target.
    Move,
    /// The two kinds of Analyze.
    Status,
}

impl Kind {
    fn of(b: &Battle, portraits: bool) -> Self {
        match b.mode {
            _ if b.auto => Self::None,
            4 if b.commands.len() == 2 => Self::Status,
            18 | 19 | 34 | 35 => Self::Move,
            16 | 17 if !portraits => Self::None,
            8..=13 if !portraits => Self::List,
            _ if !b.menu().is_empty() => Self::Menu,
            _ => Self::None,
        }
    }
}

/// Ticks for the old one to go, and for the next to come.
const OUT: u64 = 8;
const IN: u64 = 12;
/// How far that is, to be out of sight.
const REACH: f32 = 700.;
/// What goes along: all there is to the right of the cards.
const LEFT: i32 = 500;
const TOP: i32 = 200;
/// Ticks until the lower screen shows the first step of its buttons.
const LAG: i64 = 3;
/// Its pixels on this screen, by the distance from one button to the next.
const PIXEL: f32 = 88. / 37.5;
/// Ticks for the buttons to make room for more of them, or to close up.
const GLIDE: u64 = 10;
/// Where anything gets thinner at an edge that is not the screen's.
const SOFT: f32 = 46.;

/// It slows down as it arrives.
fn ease(passed: u64, all: u64) -> f32 {
    (1. - passed as f32 / all as f32).clamp(0., 1.).powi(3)
}

struct Held {
    pixels: Pixmap,
    at: [i32; 2],
    zoom: f32,
}

#[derive(Default)]
pub(super) struct Deck {
    kind: Kind,
    /// When it began to come.
    since: u64,
    /// It is the menu of a turn that has just begun.
    opening: bool,
    labels: Vec<String>,
    /// The commands there were before these, and when they changed.
    before: Vec<String>,
    changed: Option<u64>,
    /// When the last one began to go, and what it looked like.
    gone: Option<u64>,
    held: Option<Held>,
    grab: bool,
}

impl Deck {
    /// Pass every tick. `away` is for when nothing of a battle is painted.
    /// True while there is a step to repaint.
    pub(super) fn sample(&mut self, view: &View, away: bool, portraits: bool, tick: u64) -> bool {
        let battle = match view {
            View::Battle(b) if !away => Some(b),
            _ => None,
        };
        let kind = battle.map_or(Kind::None, |b| Kind::of(b, portraits));
        let labels = battle
            .filter(|_| kind == Kind::Menu)
            .map_or(&[][..], |b| b.menu());
        if kind != self.kind {
            self.since = tick;
            if self.kind != Kind::None {
                self.grab = true;
                self.gone = Some(tick);
            }
            if self.gone.is_some_and(|gone| tick - gone < OUT) {
                self.since = self.gone.unwrap_or(tick) + OUT;
            }
            self.opening =
                kind == Kind::Menu && battle.is_some_and(|b| b.opening_actor().is_some());
            self.changed = None;
            self.kind = kind;
            self.labels = labels.to_vec();
        } else if labels != self.labels {
            self.before = std::mem::replace(&mut self.labels, labels.to_vec());
            self.changed = Some(tick);
        }
        self.moving(tick)
    }

    fn moving(&self, tick: u64) -> bool {
        let within = |since: u64, ticks: u64| tick <= since + ticks;
        self.gone.is_some_and(|gone| within(gone, OUT))
            || self.changed.is_some_and(|at| within(at, GLIDE))
            || self.kind != Kind::None && within(self.since, self.lasts())
    }

    fn lasts(&self) -> u64 {
        if self.opening {
            LAG as u64 + 2 * (10 + self.labels.len() as u64)
        } else {
            IN
        }
    }

    /// How far to the right all of it still is. Nothing of it is there yet
    /// while the old one goes.
    fn way(&self, tick: u64) -> Option<f32> {
        if self.kind == Kind::None || self.opening {
            return Some(0.);
        }
        let passed = tick.checked_sub(self.since)?;
        Some(REACH * ease(passed, IN))
    }

    fn step(&self, i: i64, tick: u64) -> f32 {
        if !self.opening {
            return 0.;
        }
        let passed = tick as i64 - self.since as i64 - LAG - 2 * i;
        rail::to_go(passed.max(0)) * PIXEL
    }

    /// The help comes a step ahead of the first button.
    fn help(&self, tick: u64) -> f32 {
        self.step(-1, tick)
    }

    /// How far button `i` is from its place, and how much there is of it.
    pub(super) fn button(&self, i: usize, tick: u64) -> (f32, f32) {
        let Some(passed) = self.glide(tick) else {
            return (self.step(i as i64, tick), 1.);
        };
        let Some(was) = self.before.iter().position(|l| *l == self.labels[i]) else {
            return (0., 1. - ease(passed, GLIDE));
        };
        let place = |n: usize, i: usize| combat::command_left(n) + 88 * i as i32;
        let apart = place(self.before.len(), was) - place(self.labels.len(), i);
        (apart as f32 * ease(passed, GLIDE), 1.)
    }

    fn glide(&self, tick: u64) -> Option<u64> {
        self.changed
            .and_then(|at| tick.checked_sub(at))
            .filter(|passed| *passed < GLIDE)
    }

    /// The buttons that are on their way in are not chosen yet.
    pub(super) fn arriving(&self, i: usize, tick: u64) -> bool {
        self.step(i as i64, tick) != 0.
    }
}

impl Ui {
    /// Keep what goes as it was, before the next page is painted. Its keys
    /// stay below the next one, if that has any.
    pub(super) fn hold_deck(&mut self, view: &View) {
        if !std::mem::take(&mut self.deck.grab) {
            return;
        }
        self.deck.held = None;
        if !matches!(self.previous, View::Battle(_)) {
            return;
        }
        let end = match (view, self.strip.top()) {
            (View::Battle(b), Some(top)) if !b.keys.is_empty() || !b.strip.is_empty() => top,
            _ => 720,
        };
        let zoom = self.canvas.zoom;
        let [x, y, w, h] = place([LEFT, TOP, 1280 - LEFT, end - TOP], zoom);
        let (w, h) = (w as u32, h as u32);
        let Some(mut pixels) = Pixmap::new(w, h) else {
            return;
        };
        let wide = self.canvas.width() as usize * 4;
        let from = self.canvas.data().chunks_exact(wide).skip(y as usize);
        for (to, from) in pixels.data_mut().chunks_exact_mut(w as usize * 4).zip(from) {
            let from = &from[x as usize * 4..];
            let n = to.len().min(from.len());
            to[..n].copy_from_slice(&from[..n]);
        }
        let at = [x, y];
        self.deck.held = Some(Held { pixels, at, zoom });
    }

    /// The last one on its way out.
    pub(super) fn leaving_deck(&mut self) {
        let Some(passed) = self
            .deck
            .gone
            .and_then(|gone| self.tick.checked_sub(gone))
            .filter(|passed| *passed < OUT)
        else {
            self.deck.held = None;
            return;
        };
        let Some(held) = self.deck.held.take() else {
            return;
        };
        if held.zoom == self.canvas.zoom {
            let part = (passed + 1) as f32 / OUT as f32;
            let right = REACH * part * (0.4 + 0.6 * part);
            self.lay(&held.pixels, held.at, right);
        }
        self.deck.held = Some(held);
    }

    /// Put a picture over the page, so far to the right of its place.
    fn lay(&mut self, pixels: &Pixmap, [x, y]: [i32; 2], right: f32) {
        let zoom = self.canvas.zoom;
        let (wide, high) = (self.canvas.width() as i32, self.canvas.height() as i32);
        let w = pixels.width() as i32;
        let x = x + (right * zoom).round() as i32;
        // The canvas ends before the screen where that is wider.
        let soft = if self.viewport[0] > 1280 {
            SOFT * zoom
        } else {
            0.
        };
        let part = |at: i32| {
            let end = (wide - at) as f32;
            if end >= soft {
                255
            } else {
                (255. * end / soft) as u32
            }
        };
        let (l, r) = (x.max(0), (x + w).min(wide));
        if l >= r {
            return;
        }
        let parts: Vec<u32> = (l..r).map(part).collect();
        let stride = wide as usize * 4;
        for row in 0..(pixels.height() as i32).min(high - y) {
            let from = (row * w + l - x) as usize * 4;
            let over = pixels.data()[from..from + (r - l) as usize * 4].chunks_exact(4);
            let to = (y + row) as usize * stride + l as usize * 4;
            let under = &mut self.canvas.data_mut()[to..to + (r - l) as usize * 4];
            let both = under.chunks_exact_mut(4).zip(over).zip(&parts);
            for ((d, s), part) in both.filter(|((_, s), _)| s[3] != 0) {
                let rest = 255 - (u32::from(s[3]) * part + 127) / 255;
                for (d, s) in d.iter_mut().zip(s) {
                    let v = (u32::from(*s) * part + u32::from(*d) * rest + 127) / 255;
                    *d = v.min(255) as u8;
                }
            }
        }
    }

    /// All there is at the right of a battle, above its keys.
    pub(super) fn deck(&mut self, b: &Battle) {
        self.leaving_deck();
        let Some(right) = self.deck.way(self.tick) else {
            return;
        };
        let opens = self.deck.opening && self.deck.moving(self.tick);
        if right == 0. && !(opens && self.viewport[0] > 1280) {
            return self.battle_side(b);
        }
        let empty = Pixmap::new(self.canvas.width(), self.canvas.height()).unwrap();
        let page = std::mem::replace(&mut self.canvas.pixels, empty);
        self.battle_side(b);
        let layer = std::mem::replace(&mut self.canvas.pixels, page);
        self.lay(&layer, [0; 2], right);
    }

    /// Paint the help of the commands where it is now.
    pub(super) fn deck_help(&mut self, paint: impl FnOnce(&mut Self)) {
        let right = self.deck.help(self.tick);
        self.canvas.shift = [(right * self.canvas.zoom).round() as i32, 0];
        paint(self);
        self.canvas.shift = [0; 2];
    }

    /// The same for one of them.
    pub(super) fn deck_button(&mut self, i: usize, area: Box2, paint: impl FnOnce(&mut Self)) {
        let (right, part) = self.deck.button(i, self.tick);
        if part < 1. {
            return self.popup(area, 0., |_| part, paint);
        }
        self.canvas.shift = [(right * self.canvas.zoom).round() as i32, 0];
        paint(self);
        self.canvas.shift = [0; 2];
    }

    /// The commands that are no longer there, as they fade.
    pub(super) fn retired_buttons(&mut self) {
        let Some(passed) = self.deck.glide(self.tick) else {
            return;
        };
        let before = self.deck.before.clone();
        let left = combat::command_left(before.len());
        let y = combat::COMMANDS - self.clearance.info_lift();
        for (i, label) in before.iter().enumerate() {
            if !self.deck.labels.contains(label) {
                let x = left + 88 * i as i32;
                let part = ease(passed + 1, GLIDE);
                self.popup(
                    [x - 6, y - 20, 100, 140],
                    0.,
                    |_| part,
                    |ui| ui.command(label, [x, 88, y], true, [false; 3], (0, 1)),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(mode: u32) -> Battle {
        let labels = ["Skill", "Item", "Swap", "Next"].map(String::from);
        let [commands, waiting] = match mode {
            1 | 8 | 10 => [labels.to_vec(), vec![]],
            _ => [vec![], labels.to_vec()],
        };
        Battle {
            mode,
            commands,
            waiting,
            ..Default::default()
        }
    }

    fn run(ui: &mut Ui, b: &Battle, ticks: std::ops::Range<u64>) {
        for tick in ticks {
            let view = View::Battle(b.clone());
            let portraits = ui.skills_on_portraits;
            ui.animation[0] |= ui.deck.sample(&view, false, portraits, tick);
            ui.update(&view, tick, None);
        }
    }

    /// How much there is to the right of the cards, above the keys.
    fn there(ui: &Ui) -> usize {
        let (wide, zoom) = (ui.canvas.width() as usize, ui.canvas.zoom);
        let row = |y: i32| (y as f32 * zoom) as usize * wide * 4;
        let rows = ui.canvas.data()[row(400)..row(660)].chunks_exact(wide * 4);
        let left = (LEFT as f32 * zoom) as usize * 4;
        rows.flat_map(|r| r[left..].chunks_exact(4))
            .filter(|p| p[3] != 0)
            .count()
    }

    #[test]
    fn a_menu_comes_in_button_by_button_and_waits_for_the_last() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        run(
            &mut ui,
            &Battle {
                mode: 15,
                ..Default::default()
            },
            1..20,
        );
        assert_eq!(there(&ui), 0);
        let mut before = [f32::MAX; 4];
        for tick in 20..46 {
            run(&mut ui, &menu(16), tick..tick + 1);
            let ways = [0, 1, 2, 3].map(|i| ui.deck.button(i, tick).0);
            assert!(ways.windows(2).all(|w| w[0] <= w[1]), "{ways:?}");
            assert!(ways.iter().zip(before).all(|(w, old)| *w <= old));
            before = ways;
        }
        assert_eq!(before, [0.; 4]);
        // Nothing to press until it is the turn of the game to take it.
        let pressed = |ui: &Ui| ui.hits.iter().any(|h| matches!(h.1, Intent::Battle(_)));
        assert!(!pressed(&ui));
        run(&mut ui, &menu(1), 46..60);
        assert!(pressed(&ui));
        assert!(!ui.deck.moving(60));
    }

    #[test]
    fn passing_a_turn_or_opening_a_list_moves_nothing() {
        for portraits in [false, true] {
            let mut ui = Ui::new(None, 16. / 9.).unwrap();
            ui.battle_ui(!portraits);
            run(&mut ui, &menu(1), 1..60);
            for (i, mode) in [23, 1].into_iter().enumerate() {
                let tick = 60 + 10 * i as u64;
                for tick in tick..tick + 10 {
                    run(&mut ui, &menu(mode), tick..tick + 1);
                    assert!(!ui.deck.moving(tick), "{mode} {tick}");
                    assert!(ui.deck.gone.is_none() && ui.deck.kind != Kind::None);
                }
            }
        }
        // The items take two ticks. All of the commands stay for that.
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        run(&mut ui, &menu(8), 1..60);
        for (tick, mode) in [(60, 11), (61, 11), (62, 10), (63, 9), (64, 8)] {
            run(&mut ui, &menu(mode), tick..tick + 1);
            assert!(!ui.deck.moving(tick), "{mode}");
            assert!(ui.deck.gone.is_none() && ui.deck.kind != Kind::None);
        }
    }

    #[test]
    fn what_is_done_goes_out_before_the_next_comes_in() {
        let target = Battle {
            mode: 18,
            help: "One enemy".into(),
            list: vec![crate::battle::Entry {
                name: "Attack".into(),
                detail: "0 MP".into(),
                icon: None,
                rank: 0,
                id: None,
            }],
            ..Default::default()
        };
        let attack = Battle {
            mode: 28,
            ..Default::default()
        };
        for aspect in [1.6, 16. / 9., 21. / 9.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            run(&mut ui, &menu(8), 1..60);
            // Nothing of the move until the commands are gone.
            run(&mut ui, &target, 60..60 + OUT);
            assert_eq!(there(&ui), 0);
            run(&mut ui, &target, 60 + OUT..64 + OUT);
            let some = there(&ui);
            run(&mut ui, &target, 64 + OUT..90);
            let full = there(&ui);
            assert!(0 < some && some < full, "{some} of {full}");
            // It ends as if it had always been there.
            let mut other = Ui::new(None, aspect).unwrap();
            run(&mut other, &target, 1..90);
            assert!(ui.canvas.data() == other.canvas.data());
            // As it is carried out, it goes on to the side.
            let mut last = full;
            for tick in 90..90 + OUT {
                run(&mut ui, &attack, tick..tick + 1);
                let now = there(&ui);
                assert!(now <= last && (tick > 90 || now > full / 2));
                last = now;
            }
            run(&mut ui, &attack, 90 + OUT..120);
            assert_eq!(there(&ui), 0);
            assert!(ui.deck.held.is_none());
        }
    }
}
