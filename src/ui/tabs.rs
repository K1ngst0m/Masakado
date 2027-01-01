//! A demon's tabs change as they do on the lower screen: the old one leaves
//! to one side and the next one follows it, over a backdrop that stays. The
//! box of help empties, and the new keys come up one after another.
use super::*;
use crate::book::Book;
use crate::camp::Skills;
use crate::mido::Page;
use crate::status::{Content, Status, Turn};

/// Ticks for the old one to leave, at an even pace.
const OUT: u64 = 8;
/// Ticks for the next one to come in, slower and slower.
const IN: u64 = 20;
/// The sheet from its heading down to the box of help.
const BODY: Box2 = [0, 216, 520, glass::FOOT - 216];
/// The same of one without a box, down to the band.
const WHOLE: Box2 = [0, 216, 520, glass::BAND[0] - 216];

/// Whether a page has no box of help.
pub(super) fn bare(v: &Status) -> bool {
    matches!(v.content, Content::Profile { .. })
}

fn unboxed(v: &View) -> bool {
    matches!(v, View::Status(v) if bare(v))
}

/// Whether it is the cards of the party.
fn carded(v: &View) -> bool {
    matches!(v, View::Status(v) if matches!(v.content, Content::Roster { .. }))
}

struct Change<T = View> {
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

/// Ticks until the old one leaves, and from then until the next one comes.
fn pace(from: &View, turn: &Turn, back: bool, listed: bool) -> [u64; 2] {
    let tag = |v: &View| match v {
        View::Mido(v) => v.tag,
        _ => "",
    };
    let confirms = |v: &View| tag(v) == "fusion_confirm";
    if tag(from) == "fusion_inherit" {
        return [2, OUT + 4];
    }
    let to = turn.to.as_deref();
    match (from.listed(), turn.tab) {
        // The skills before a fusion have the demon's pages made first.
        (true, 0) => [2, 4],
        (true, _) if confirms(from) => [0, OUT + 2],
        (false, _) if to.is_some_and(confirms) => [0, OUT + 2],
        (true, _) if tag(from) == "fusion_recommended" && !to.is_some_and(confirms) => [4, OUT],
        (true, _) => [2, OUT],
        (false, 0) if listed && !back => [0, 4],
        _ => [0, enters(back)],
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
    /// The list at Mido's as it was left. The game is late to have it again.
    list: Option<View>,
    /// The skills of one demon, and those of all of them.
    skills: Option<Change<Skills>>,
    /// The last press of L, R or B.
    pressed: Option<(u64, Pad)>,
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
            View::Status(_) => view,
            View::Mido(_) | View::Book(_) if view.tab().is_some() => view,
            // The cards are on their way back to whom something is used on.
            View::Camp(c) if is_tab(c) && self.change.is_some() => {
                cards = View::Status(Status::recipients(c));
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
        let begins = v.turn().is_some() && !self.turning;
        self.turning = v.turn().is_some();
        if let (true, Some(turn)) = (begins, v.turn()) {
            if let View::Status(cards) = v {
                if carded(v) {
                    self.cards = Some(cards.clone());
                }
            }
            let mut from = v.clone();
            from.set_turn(None);
            let keys = std::mem::take(&mut self.keys);
            if from.tab_keys().is_empty() {
                from.set_tab_keys(keys);
            }
            if from.listed() && turn.tab != 0 {
                self.list = Some(from.clone());
            }
            let listed = self.list.is_some();
            // Back to the list it goes on to the left, as if by R.
            let closed = self
                .pressed
                .is_some_and(|(since, key)| key == Pad::B && tick - since <= NOTICE);
            let back = turn.back && !(closed && listed);
            let [wait, enters] = pace(&from, turn, back, listed);
            self.change = Some(Change {
                from,
                seen: None,
                back,
                since: tick + wait,
                enters,
                risen: None,
            });
            return true;
        }
        if v.turn().is_none() && !v.tab_keys().is_empty() {
            self.keys = v.tab_keys().to_vec();
        }
        let list = self.list.as_ref();
        let Some(change) = &mut self.change else {
            return false;
        };
        let passed = tick.saturating_sub(change.since);
        if let Some(next) = change.next(v, list) {
            // The choice of skills takes the game longer to fill.
            let choice = matches!(&next, View::Mido(v) if v.tag == "fusion_inherit");
            if choice && change.seen.is_none() {
                change.enters = change.enters.max(OUT + 2);
            }
            change.seen = Some(next);
        } else if change.seen.is_none() {
            change.enters = change.enters.max(passed + 1);
        }
        let next = change.seen.as_ref();
        // The game has the old ones a little longer.
        if passed >= change.enters + 2
            && next
                .is_some_and(|v| !v.tab_keys().is_empty() && v.tab_keys() != change.from.tab_keys())
        {
            change.risen.get_or_insert(tick);
        }
        let up = change
            .risen
            .map_or(v.turn().is_none(), |since| tick >= since + RISE);
        if passed >= change.end() && up && v.turn().is_none() {
            self.change = None;
            return true;
        }
        passed <= change.end() || !up
    }

    /// Both keys of the Skill page say the same, so only the one pressed
    /// tells the side.
    pub(super) fn press(&mut self, tick: u64, buttons: Pad) {
        let new = buttons & !self.held & (Pad::L | Pad::R | Pad::B);
        self.held = buttons;
        if !new.is_empty() {
            self.pressed = Some((tick, new));
        }
    }

    fn sample_skills(&mut self, v: &Skills, tick: u64) -> bool {
        self.change = None;
        let begins = v.keys.is_empty() && !self.turning && !self.keys.is_empty();
        self.turning = v.keys.is_empty();
        let pressed = self.pressed.filter(|(since, key)| {
            let turns = key.intersects(Pad::L | Pad::R);
            begins && turns && v.sort.is_none() && tick - since <= NOTICE
        });
        if let Some((_, key)) = pressed {
            let back = key.contains(Pad::L);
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

impl Change {
    /// The page that comes, as far as there is one.
    fn next(&self, v: &View, list: Option<&View>) -> Option<View> {
        let mut next = match v.turn() {
            None => v,
            Some(turn) => {
                let known = list.filter(|_| turn.tab == 0 && !self.from.listed());
                turn.to.as_deref().or(known)?
            }
        }
        .clone();
        // The game can be without them for a moment as a tab takes over.
        if let Some(seen) = self.seen.as_ref().filter(|_| next.tab_keys().is_empty()) {
            next.set_tab_keys(seen.tab_keys().to_vec());
        }
        Some(next)
    }
}

/// Whom to use something on is one of the tabs, too.
pub(super) fn is_tab(c: &crate::camp::Camp) -> bool {
    c.targeting() && c.stock.sort.is_none()
}

/// The sheet without the row the cursor is on, which it leaves for the way.
fn plain(v: &Status) -> Status {
    let mut content = v.content.clone();
    if let Content::History { selected, .. } = &mut content {
        *selected = usize::MAX;
    }
    Status {
        content,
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
    pub(super) fn turn_tabs(&mut self, v: &View) -> bool {
        let Some(change) = self.tabs.change.take() else {
            return false;
        };
        // It may stand for a moment before it leaves.
        let waits = self.tick < change.since;
        let passed = self.tick.saturating_sub(change.since);
        let next = change.next(v, self.tabs.list.as_ref());
        let next = next.or(change.seen.clone()).map(|mut page| {
            if let View::Status(page) = &mut page {
                remember(page, self.tabs.cards.as_ref());
            }
            page
        });
        let next = next.as_ref();
        let there = v.turn().is_none() && passed >= change.end();
        let [old, new] = change.places(passed);
        self.sheet_page();
        let first = self.hits.len();
        for (page, at, lit) in [(Some(&change.from), old, waits), (next, new, there)] {
            self.hits.truncate(first);
            let (Some(page), Some(at)) = (page, at) else {
                continue;
            };
            let clip = if unboxed(page) { WHOLE } else { BODY };
            let right = at * BODY[2] as f32;
            self.popup(clip, right, |_| 1., |ui| ui.tab_body(page, lit));
        }
        if !there && !waits {
            self.edge = None;
            // The light on a card waits until it is in its place.
            self.lit_cards.clear();
        }
        // The box and the keys keep their place.
        let coming = passed >= change.enters;
        let below = if coming { next } else { Some(&change.from) };
        let empty = Default::default();
        match below {
            Some(View::Status(page)) => {
                let sheet = !matches!(page.content, Content::Roster { .. });
                // Only of the cards does the game say something on the way.
                let told = waits || coming && (!sheet || there);
                let help = if told { &page.help } else { &empty };
                let history = matches!(page.content, Content::History { .. });
                if bare(page) || old.is_some() && unboxed(&change.from) {
                } else if history {
                    let [top, tall] = glass::BAND;
                    self.rect([0, top, 520, tall], 0, 255);
                    self.history_box(help);
                } else {
                    self.footer_box(520, sheet, help);
                }
            }
            Some(View::Mido(Page { help, .. }) | View::Book(Book { help, .. })) => {
                let [top, tall] = glass::BAND;
                self.rect([0, top, 520, tall], 0, 255);
                // Of some lists it does so, too.
                let early = matches!(below, Some(View::Mido(v)) if match v.tag {
                    "fusion_pairs" | "fusion_inherit" => true,
                    "fusion_recommended" => change.from.listed(),
                    _ => false,
                });
                // That of the fusions stays until there are skills to choose.
                let kept = matches!(below, Some(View::Mido(v)) if v.onward);
                let told = waits || kept || coming && (there || early);
                if !(old.is_some() && unboxed(&change.from)) {
                    self.fusion_box(if told { help } else { &empty });
                }
            }
            _ => self.footer_box(520, false, &empty),
        }
        // Those of the cards stay until the cards are gone, and those before
        // the Compendium until it has its own.
        let stay = carded(&change.from) && passed < OUT
            || matches!(next, Some(View::Book(_))) && change.risen.is_none();
        if let (Some(since), Some(page)) = (change.risen, below) {
            self.rising_keys(page.tab_keys(), Some((self.tick - since) as f32));
        } else if !coming || stay {
            self.rising_keys(change.from.tab_keys(), None);
        }
        // Nothing takes a click until the game does.
        if v.turn().is_some() || v.tab_keys().is_empty() {
            self.hits.truncate(first);
        }
        self.tabs.change = Some(change);
        true
    }

    /// What is above the box of help, with or without its cursor.
    fn tab_body(&mut self, v: &View, lit: bool) {
        match v {
            View::Status(v) if lit => self.status_body(v),
            View::Status(v) => self.status_body(&plain(v)),
            View::Mido(v) => {
                self.mido_sheet(v, lit);
            }
            View::Book(v) => self.book_sheet(v, lit),
            _ => (),
        }
    }

    /// The keys of a sheet, some ticks after they began to come up.
    fn rising_keys(&mut self, keys: &[Action], risen: Option<f32>) {
        self.key_rise = risen;
        // Soft where they come from: the screen goes on below the band.
        let left = risen.map_or(0., |t| (1. - t / RISE as f32).clamp(0., 1.));
        let [top, tall] = glass::BAND;
        let end = (top + tall) as f32;
        let shown = |y: f32| 1. - left * (1. - ((end - y) / 20.).clamp(0., 1.));
        let all = std::mem::replace(&mut self.all_keys, true);
        self.popup([0, top, 520, tall], 0., shown, |ui| ui.band_keys(520, keys));
        self.all_keys = all;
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
        self.sheet_page();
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
                from: View::Status(profile(&[])),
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
                tab: 9,
                back,
                to: to.map(|v| Box::new(View::Status(v))),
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
            let rows = ui.layer().data().chunks_exact(wide).skip(661).take(40);
            let light = |p: &[u8]| p[0] > 240;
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

    fn demon(id: u16, name: &str) -> crate::mido::Demon {
        crate::mido::Demon {
            id,
            level: 6,
            name: name.into(),
            race: "Yoma".into(),
            ..Default::default()
        }
    }

    /// One of Mido's lists.
    fn list(tag: &'static str) -> View {
        let keys = vec![Action(Pad::L, "Profile"), Action(Pad::R, "Skill")];
        let help = ["Bind Resistance".into(), String::new()];
        if tag == "book" {
            let row = |id, name| crate::book::Row {
                demon: demon(id, name),
                price: Some(978),
                vitals: None,
                old: 978,
                grown: false,
            };
            return View::Book(Book {
                tag,
                title: "Compendium",
                money: 2000,
                rows: vec![row(78, "Angel"), row(79, "Fuxi")],
                start: 0,
                count: 2,
                row: 0,
                menu: vec![],
                focus: 0,
                caption: "",
                help,
                keys,
                away: None,
                turn: None,
            });
        }
        View::Mido(Page {
            tag,
            phase: 2,
            limit: 6,
            pairs: vec![[demon(78, "Angel"), demon(79, "Fuxi")]; 2],
            results: vec![demon(80, "Centaur"), demon(81, "Strigoii")],
            components: vec![demon(78, "Angel"); 3],
            charges: vec![Some(0); 2],
            menu: vec!["Search".into(), "Special".into()],
            help,
            keys,
            ..Default::default()
        })
    }

    fn pass(ui: &mut Ui, view: &View, tick: u64) -> Vec<u8> {
        let changed = ui.tabs.sample(view, tick);
        ui.animation[0] |= changed;
        ui.update(view, tick, None);
        ui.layer().data().to_vec()
    }

    #[test]
    fn a_list_at_midos_slides_to_a_demons_pages_and_back() {
        let sheet = || {
            let keys = [Action(Pad::L, "All"), Action(Pad::R, "History")];
            View::Status(skills("status_skills", &keys))
        };
        let held = |mut page: View, tab, back, to: Option<View>| {
            match &mut page {
                View::Status(v) => v.tag = "status_transition",
                View::Mido(v) => v.phase = 31,
                View::Book(v) => v.tag = "book_return",
                _ => unreachable!(),
            }
            page.set_tab_keys(vec![]);
            let to = to.map(Box::new);
            page.set_turn(Some(Turn { tab, back, to }));
            page
        };
        for tag in [
            "fusion_recommended",
            "fusion_pairs",
            "fusion_special",
            "book",
        ] {
            let mut ui = Ui::new(None, 16. / 9.).unwrap();
            for tick in 1..=3 {
                pass(&mut ui, &list(tag), tick);
            }
            // By R. The game has the other page a little later.
            let mut seen = vec![];
            for tick in 4..32 {
                let to = (tick >= 13).then(sheet);
                seen.push(pass(&mut ui, &held(list(tag), 1, false, to), tick));
                assert!(ui.hits.is_empty(), "{tag} {tick}");
            }
            let change = ui.tabs.change.as_ref().unwrap();
            assert!(!change.back && change.enters == OUT);
            let still = seen.windows(2).filter(|w| w[0] == w[1]).count();
            assert!(still < 8, "{tag}: {still}");
            for tick in 32..70 {
                pass(&mut ui, &sheet(), tick);
            }
            assert!(!ui.tabs.changing());
            let mut fresh = Ui::new(None, 16. / 9.).unwrap();
            assert!(pass(&mut ui, &sheet(), 70) == pass(&mut fresh, &sheet(), 70));
            // Back by L, and by B, which goes on to the left instead.
            for (key, start) in [(Pad::L, 71), (Pad::B, 271)] {
                for tick in start - 10..start {
                    pass(&mut ui, &sheet(), tick);
                }
                ui.tabs.press(start - 2, key);
                let late = tag == "fusion_recommended";
                let mut seen = vec![];
                for tick in start..start + 22 {
                    let to = (!late).then(|| list(tag));
                    seen.push(pass(&mut ui, &held(sheet(), 0, true, to), tick));
                    assert!(ui.hits.is_empty(), "{tag} {tick}");
                }
                let change = ui.tabs.change.as_ref().unwrap();
                assert_eq!(change.back, key == Pad::L);
                // The list is on its way before the game has it again.
                assert!(change.seen.is_some());
                let still = seen.windows(2).filter(|w| w[0] == w[1]).count();
                assert!(still < 4, "{tag}: {still}");
                for tick in start + 22..start + 70 {
                    pass(&mut ui, &list(tag), tick);
                }
                assert!(!ui.tabs.changing());
                let at = start + 70;
                let mut fresh = Ui::new(None, 16. / 9.).unwrap();
                assert!(pass(&mut ui, &list(tag), at) == pass(&mut fresh, &list(tag), at));
                assert_eq!(ui.hits, fresh.hits);
                ui.tabs.press(at, Pad::empty());
            }
        }
    }

    #[test]
    fn the_box_and_the_keys_stay_on_the_way_to_the_skills_of_a_fusion() {
        for tag in ["fusion_pairs", "fusion_special"] {
            let leaving = || {
                let mut page = list(tag);
                if let View::Mido(v) = &mut page {
                    (v.phase, v.onward) = (33, true);
                }
                page.set_turn(Some(Turn {
                    tab: 0,
                    back: false,
                    to: None,
                }));
                page
            };
            let mut ui = Ui::new(None, 16. / 9.).unwrap();
            // The box of help and the keys below it.
            let below = |shot: &[u8], ui: &Ui| {
                let wide = ui.canvas.width() as usize * 4;
                let rows = shot.chunks_exact(wide).skip(glass::FOOT as usize + 2);
                rows.flat_map(|row| row[..4 * 520].to_vec())
                    .collect::<Vec<_>>()
            };
            let step = |ui: &mut Ui, view: &View, tick| {
                let changed = ui.closing_list.sample(view, tick);
                ui.animation[0] |= changed;
                pass(ui, view, tick)
            };
            let first = step(&mut ui, &list(tag), 1);
            let stays = below(&first, &ui);
            for tick in 2..12 {
                let shot = step(&mut ui, &leaving(), tick);
                assert!(below(&shot, &ui) == stays, "{tag} {tick}");
            }
            // The skills come in from the side instead of being there at once.
            let mut seen = vec![];
            for tick in 12..40 {
                seen.push(step(&mut ui, &list("fusion_inherit"), tick));
            }
            let moved = seen.windows(2).filter(|w| w[0] != w[1]).count();
            assert!(moved > 15, "{tag}: {moved}");
        }
    }

    #[test]
    fn a_page_that_is_late_is_waited_for() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        let mut from = list("fusion_pairs");
        pass(&mut ui, &from, 1);
        from.set_tab_keys(vec![]);
        from.set_turn(Some(Turn {
            tab: 1,
            back: false,
            to: None,
        }));
        for tick in 2..40 {
            pass(&mut ui, &from, tick);
        }
        for tick in 40..50 {
            let page = View::Status(skills("status_skills", &[Action(Pad::L, "All")]));
            pass(&mut ui, &page, tick);
        }
        let change = ui.tabs.change.as_ref().unwrap();
        let [_, at] = change.places(40 - change.since);
        assert_eq!(at, Some(1.));
    }

    #[test]
    fn the_light_on_the_history_goes_before_the_page_does() {
        let page = Status {
            tag: "status_history",
            content: Content::History {
                first: 0,
                entries: vec![(17, 1), (18, 1)],
                selected: 0,
                sort: None,
            },
            ..profile(&[Action(Pad::L, "Skill")])
        };
        let green = |ui: &Ui| {
            let pixels = ui.layer().data().chunks_exact(4);
            let lit = |p: &&[u8]| p[1] > 215 && p[2] < 140;
            pixels.filter(lit).count()
        };
        for back in [false, true] {
            let mut ui = Ui::new(None, 5. / 3.).unwrap();
            for tick in 1..=5 {
                ui.animation[1] |= ui.history_flash.sample(tick, Some(0.8));
                show(&mut ui, &page, tick);
            }
            let lit = green(&ui);
            assert!(lit > 1000, "{lit}");
            let held = Status {
                keys: vec![],
                turn: Some(Turn {
                    tab: 1,
                    back,
                    to: None,
                }),
                ..page.clone()
            };
            for tick in 6..20 {
                ui.animation[1] |= ui.history_flash.sample(tick, Some(0.8));
                show(&mut ui, &held, tick);
                let left = green(&ui);
                assert!(left < lit / 10, "{back} {tick}: {left} of {lit}");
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
                turn: Some(Turn {
                    tab: 5,
                    back,
                    to: None,
                }),
                ..page.clone()
            };
            let mut seen = vec![ui.layer().data().to_vec()];
            for tick in 4..30 {
                if tick >= 12 {
                    // The game goes without it for two ticks before the end.
                    let to = (tick < 28).then(|| Box::new(View::Status(profile(&new))));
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
