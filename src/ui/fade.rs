//! The Camp menu comes in as the squares behind it do, one after another from
//! the bottom left to the top right, and goes as they go. Each spot shows one
//! page or the other: a dissolve shows both, and reads as double.
//!
//! From one page of it to the next only what changes goes, down to the plain
//! backdrop, before the new comes up from it. The rest keeps still. Moving
//! edges as far as this screen is wide are hard on the eyes.
use super::*;

/// The game's squares across and down.
const GRID: [u32; 2] = [6, 4];
/// Guest display ticks from one diagonal of squares to the next.
const NEXT: u64 = 2;
/// Ticks a square grows for, from an eighth of its size.
const GROWTH: u64 = 14;
/// Ticks until the last diagonal has its turn.
const TURNS: u64 = (GRID[0] + GRID[1] - 2) as u64 * NEXT;
/// Ticks for what changes on a page to go, and for the new to come.
const GONE: u64 = 6;
const THERE: u64 = 14;
/// Ticks from the button until the lower screen shows anything of it.
const LAG: u64 = 3;

/// How much of the backdrop lies over what changes.
fn veil(passed: u64) -> f32 {
    if passed < GONE {
        (passed + 1) as f32 / (GONE + 1) as f32
    } else {
        let part = ((passed - GONE) as f32 / THERE as f32).min(1.);
        1. - part * part * (3. - 2. * part)
    }
}

/// All of a sheet.
const WHOLE: [f32; 4] = [0., 0., 1., 1.];

/// The rows of the canvas that change from one page to the next.
fn changing(from: &View, to: &View) -> Option<[i32; 2]> {
    match (from, to) {
        (View::Camp(a), View::Camp(b)) if !a.targeting() && !b.targeting() => {
            let top = if a.stock.compact == b.stock.compact {
                super::camp::middle(b)
            } else {
                super::camp::HEADING
            };
            Some([top, super::camp::COMMAND_TOP])
        }
        // They share the heading.
        (View::Camp(c), View::Inventory(_)) | (View::Inventory(_), View::Camp(c))
            if !c.targeting() =>
        {
            Some([super::camp::HEADING, i32::MAX])
        }
        _ => None,
    }
}

/// Pages that go and come by way of the backdrop: those of the menu, and the
/// slots it saves to.
fn paged(view: &View) -> bool {
    solid(view) || over_scene(view) || matches!(view, View::Files { .. })
}

/// A page as it was when another replaced it.
struct Held {
    pixels: Pixmap,
    zoom: f32,
    foot: Option<i32>,
    /// It lies over the canvas and leaves, or under it while that comes in.
    above: bool,
}

#[derive(Default)]
pub(super) struct Fade {
    held: Option<Held>,
    /// What the page on show took over from.
    from: View,
    /// How many pages were held so far, to tell one from the next.
    count: u64,
    since: Option<u64>,
    tick: u64,
    /// The page on show came by sliding, and goes so.
    slides: bool,
    /// The squares grow, as those of the game do when the menu opens.
    /// Otherwise each is there, or gone, at once.
    grows: bool,
    /// The page has the squares whose turn is yet to come, as when it leaves.
    late: bool,
    /// What changes goes by way of the backdrop instead: these rows of the
    /// canvas. There are no squares.
    dips: Option<[i32; 2]>,
    /// The page goes, and the backdrop stays until the next is there.
    waits: bool,
    /// It was turned back, and the turns are taken back with it.
    back: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// The page on show.
    Page,
    /// One that was replaced.
    Held,
    /// The backdrop, over what changes between them.
    Cover,
}

/// One picture to lay over the scene.
pub struct Sheet<'a> {
    pub pixels: &'a Pixmap,
    /// The squares of it on show, if not all of it is.
    pub squares: Option<Squares>,
    pub zoom: f32,
    pub inset: i32,
    /// The part of it on show, left, top, right and bottom, if it has no squares.
    pub area: [f32; 4],
    /// How far to the right of its place it is, of its width.
    pub shift: f32,
    pub opacity: f32,
    pub revision: u64,
    pub damage: Option<[u32; 4]>,
    pub kind: Kind,
}

/// The squares of a page on show.
#[derive(Clone, Copy)]
pub struct Squares {
    /// Ticks since the first one's turn.
    at: u64,
    grows: bool,
    late: bool,
}

impl Squares {
    /// Left, top, right and bottom of each, on a page whose sides are 1.
    pub fn areas(self) -> impl Iterator<Item = [f32; 4]> {
        let [across, down] = GRID;
        (0..across * down).filter_map(move |i| {
            let (x, y) = (i % across, i / across);
            let turn = u64::from(x + down - 1 - y) * NEXT;
            let size = match self.at.checked_sub(turn) {
                None => 0.,
                Some(since) if self.grows => ((since + 2) as f32 / (GROWTH + 2) as f32).min(1.),
                Some(_) => 1.,
            };
            let size = if self.late { 1. - size } else { size };
            // Neighbors in full size share their sides exactly.
            let side = |n: u32, of: u32, end: f32| {
                let place = if size == 1. {
                    end
                } else {
                    0.5 + (end - 0.5) * size
                };
                (n as f32 + place) / of as f32
            };
            (size > 0.).then(|| {
                [
                    side(x, across, 0.),
                    side(y, down, 0.),
                    side(x, across, 1.),
                    side(y, down, 1.),
                ]
            })
        })
    }
}

/// These fill the picture to its edges. Only they can cover another page
/// while they fade: whatever shows the scene has gaps.
fn solid(view: &View) -> bool {
    match view {
        View::Camp(c) => !c.targeting(),
        View::Inventory(_)
        | View::Challenges(_)
        | View::Apps(_)
        | View::PlayLog(_)
        | View::Difficulty(_) => true,
        _ => false,
    }
}

/// Pages of the menu the scene is a part of. The game draws half of each.
fn over_scene(view: &View) -> bool {
    match view {
        View::Camp(c) => c.targeting(),
        View::Skills(_) | View::Status(_) | View::Shop(_) => true,
        _ => false,
    }
}

/// The Camp menu shows the stock, or what is equipped. Its buttons have a way
/// in of their own.
fn same(a: &View, b: &View) -> bool {
    match (a, b) {
        (View::Camp(x), View::Camp(y)) if solid(a) && solid(b) => {
            (x.parent == "Equip") == (y.parent == "Equip")
        }
        _ if solid(a) && solid(b) => std::mem::discriminant(a) == std::mem::discriminant(b),
        _ => !solid(a) && !solid(b),
    }
}

/// Back from whom a skill is used on. Both are over the scene, and the list
/// comes in as it does from anywhere else.
fn back_to_skills(from: &View, to: &View) -> bool {
    matches!((from, to), (View::Camp(c), View::Skills(_)) if c.targeting())
}

impl Fade {
    fn steps(&self) -> u64 {
        match (self.dips.is_some(), self.grows) {
            (true, _) => GONE + THERE,
            (_, true) => TURNS + GROWTH,
            _ => TURNS,
        }
    }

    fn passed(&self) -> u64 {
        let steps = if self.waits { GONE } else { self.steps() };
        self.since
            .map_or(steps, |since| self.tick.saturating_sub(since).min(steps))
    }

    /// How much of the backdrop lies over what changes.
    fn veil(&self) -> f32 {
        match self.since {
            Some(since) if self.tick >= since => veil(self.passed()),
            _ => 0.,
        }
    }

    /// Have what changes go, from as much of it as there is.
    fn dip(&mut self, rows: [i32; 2], lag: u64) {
        let under_way = self.since.is_some() && self.dips.is_some();
        let shown = if under_way { self.veil() } else { 0. };
        let done = (shown * (GONE + 1) as f32).round() as u64;
        self.since = Some(match done.checked_sub(1) {
            Some(done) => self.tick.saturating_sub(done),
            None => self.tick + lag,
        });
        self.dips = Some(rows);
        (self.grows, self.late, self.back) = (false, false, false);
    }

    /// What is on show of the page that comes in or leaves.
    fn squares(&self) -> Option<Squares> {
        self.since.filter(|_| self.dips.is_none())?;
        let passed = self.passed();
        Some(Squares {
            at: if self.back {
                self.steps() - passed
            } else {
                passed
            },
            grows: self.grows,
            late: self.late,
        })
    }
}

impl Ui {
    /// Call it before the page is painted over.
    pub(super) fn fade_pages(&mut self, view: &View, tick: u64) {
        // Loading the first menu can hold up several frames. None of the way
        // is lost to that.
        if let Some(since) = &mut self.fade.since {
            *since += tick.saturating_sub(self.fade.tick).saturating_sub(2);
        }
        self.fade.tick = tick;
        let slides = self.glide.is_some_and(|to| to != 0.);
        if std::mem::replace(&mut self.fade.slides, slides) || slides {
            self.fade = Fade {
                count: self.fade.count,
                slides,
                tick,
                ..Fade::default()
            };
            return;
        }
        if self.fade.waits {
            // Once it is gone, time stands still until the next is there.
            let gone = tick.saturating_sub(GONE);
            self.fade.since = self.fade.since.map(|since| since.max(gone));
        }
        let waited = std::mem::take(&mut self.fade.waits);
        let (was, now) = (solid(&self.previous), solid(view));
        let kind = std::mem::discriminant::<View>;
        let back = back_to_skills(&self.previous, view);
        let other = if waited {
            kind(&self.previous) != kind(view)
        } else {
            was || now || back
        };
        let whole = [i32::MIN, i32::MAX];
        // The play log is found out late, when it has begun to go.
        let told = self.arriving || self.parting.is_some();
        let lag = if told && !matches!(self.previous, View::PlayLog(_)) {
            LAG
        } else {
            0
        };
        if other && (back || !same(&self.previous, view)) || waited && other {
            let between = paged(&self.previous) && paged(view);
            let rows = changing(&self.previous, view).unwrap_or(whole);
            if waited {
                self.fade.waits = between && self.parting.is_some();
                let gone = self.fade.passed() >= GONE;
                if between {
                    if !gone {
                        self.fade.held = Some(self.hold(false));
                        self.fade.count += 1;
                    }
                    self.fade.from = self.previous.clone();
                    return;
                }
                // Only the backdrop is left to go.
                self.fade = Fade {
                    held: Some(Held {
                        pixels: self.panel.plain.clone(),
                        zoom: 1.,
                        foot: None,
                        above: true,
                    }),
                    from: self.previous.clone(),
                    count: self.fade.count + 1,
                    since: Some(tick),
                    tick,
                    late: true,
                    ..Fade::default()
                };
                return;
            }
            if between && self.leaving() {
                // The page before is still going. The newest comes after it.
                self.fade.dips = Some(
                    self.fade
                        .dips
                        .map_or(rows, |[top, end]| [top.min(rows[0]), end.max(rows[1])]),
                );
                self.fade.from = self.previous.clone();
                return;
            }
            // One turned back halfway goes on from where it was.
            let rest = self.fade.steps() - self.fade.passed();
            let turned = self.fade.since.is_some()
                && self.fade.dips.is_none()
                && !between
                && same(&self.fade.from, view);
            // A list that has just gone is still on the canvas.
            let gone =
                self.popups.leaving(&self.previous) && !self.popups.going(&self.previous, tick);
            let empty =
                gone || self.previous == View::Hidden && !self.popups.leaving(&self.previous);
            self.fade.held = (!empty).then(|| self.hold(!now && !between));
            self.fade.count += 1;
            if between {
                self.fade.dip(rows, lag);
                self.fade.waits = self.parting.is_some();
                self.fade.from = self.previous.clone();
                return;
            }
            self.fade.dips = None;
            if turned {
                self.fade.back = !self.fade.back;
            } else {
                self.fade.back = false;
                self.fade.late = !now && !between;
                // Only from outside. Between its pages the squares are there.
                let outside = |v: &View| {
                    matches!(
                        v,
                        View::Hidden | View::Actions(_) | View::Town(_) | View::Field(..)
                    )
                };
                self.fade.grows = now && outside(&self.previous);
            }
            self.fade.from = self.previous.clone();
            self.fade.since = Some(tick - if turned { rest.min(tick) } else { 0 });
        } else if let Some(parting) = self.parting.filter(|_| paged(view)) {
            self.fade.waits = true;
            if !waited && !self.leaving() {
                let rows = match parting {
                    crate::camp::Parting::Whole => whole,
                    crate::camp::Parting::BelowHeading => [super::camp::HEADING, i32::MAX],
                };
                self.fade.held = None;
                self.fade.dip(rows, lag);
            }
        } else if self.fade.passed() >= self.fade.steps() {
            self.fade.since = None;
            self.fade.held = None;
        }
    }

    fn hold(&self, above: bool) -> Held {
        Held {
            pixels: self.layer().clone(),
            zoom: self.canvas.zoom,
            foot: self.foot,
            above,
        }
    }

    /// Whether a part of a page is still there though the game shows nothing.
    fn rests(&self) -> bool {
        self.popups.leaving(&self.previous) || self.panel_turn.shows()
    }

    /// Whether the page before is still to be seen, on its way out.
    pub fn leaving(&self) -> bool {
        let fade = &self.fade;
        let under_way = fade.since.is_some() && fade.held.is_some();
        under_way && fade.dips.is_some() && fade.passed() < GONE
    }

    fn cover(&self) -> Option<Sheet<'_>> {
        self.fade.since?;
        let rows = self.fade.dips?;
        let plain = &self.panel.plain;
        let height = plain.height() as i32;
        let [top, end] = rows.map(|y| {
            let y = y.saturating_add((height - 720) / 2).clamp(0, height);
            y as f32 / height as f32
        });
        Some(Sheet {
            pixels: plain,
            squares: None,
            area: [0., top, 1., end],
            shift: 0.,
            opacity: self.fade.veil(),
            zoom: 1.,
            inset: 0,
            revision: 1,
            damage: None,
            kind: Kind::Cover,
        })
    }

    /// The rows of the page the backdrop lies over, of 1, and how much of it.
    pub fn covered(&self) -> Option<([f32; 2], f32)> {
        let cover = self.cover()?;
        Some(([cover.area[1], cover.area[3]], cover.opacity))
    }

    /// The squares of the page on show, while it comes in.
    pub fn page_squares(&self) -> Option<Squares> {
        let above = self.fade.held.as_ref().is_some_and(|held| held.above);
        self.fade.squares().filter(|_| !above)
    }

    /// The part of the page on show, and how far to the right of its place.
    pub fn glided(&self) -> ([f32; 4], f32) {
        let shift = self.glide.unwrap_or(0.);
        ([(-shift).max(0.), 0., 1. - shift.max(0.), 1.], shift)
    }

    /// Whether the scene is a part of the page on show.
    pub fn over_scene(&self) -> bool {
        over_scene(&self.previous) || self.foot.is_some()
    }

    /// What to lay over the scene, from the bottom up.
    pub fn sheets(&self) -> impl Iterator<Item = Sheet<'_>> {
        let leaving = self.leaving();
        let squares = self.fade.squares();
        let above = self.fade.held.as_ref().is_some_and(|held| held.above);
        let (area, shift) = self.glided();
        let live = (self.previous != View::Hidden || self.rests()).then(|| Sheet {
            pixels: self.layer(),
            squares: if above { None } else { squares },
            zoom: self.canvas.zoom,
            inset: self.battle_inset(),
            area,
            shift,
            opacity: 1.,
            revision: self.revision,
            damage: self.damage.map(|[area]| area),
            kind: Kind::Page,
        });
        let held = self.fade.held.as_ref().map(|held| Sheet {
            pixels: &held.pixels,
            squares: if above { squares } else { None },
            zoom: held.zoom,
            inset: 0,
            area: WHOLE,
            shift: 0.,
            opacity: 1.,
            revision: self.fade.count,
            damage: None,
            kind: Kind::Held,
        });
        let order = if above { [live, held] } else { [held, live] };
        let cover = self.cover();
        let dips = cover.is_some();
        let shown = move |sheet: &Sheet| !dips || (sheet.kind == Kind::Held) == leaving;
        let going = dips && leaving;
        let below = match &self.fade.held {
            Some(held) if going => held.foot,
            _ => self.foot,
        };
        let foot = below.and_then(|wide| self.foot(wide));
        // Only so much of the page goes. What is below is the next one already.
        let height = self.panel.plain.height() as f32;
        let end = cover.as_ref().map_or(1., |cover| cover.area[3]);
        let next = (going && end * height < height - 1.).then(|| Sheet {
            pixels: self.layer(),
            squares: None,
            zoom: self.canvas.zoom,
            inset: 0,
            area: [0., end, 1., 1.],
            shift: 0.,
            opacity: 1.,
            revision: self.revision,
            damage: self.damage.map(|[area]| area),
            kind: Kind::Page,
        });
        let sheets = order.into_iter().flatten().filter(shown);
        sheets.chain(next).chain(foot).chain(cover)
    }

    /// The backdrop of a sheet beside a portrait goes on to the end of the
    /// screen, below the canvas.
    fn foot(&self, wide: i32) -> Option<Sheet<'_>> {
        let plain = &self.panel.plain;
        let (w, h) = (plain.width() as f32, plain.height() as f32);
        let [x, y] = [(w - 1280.) / 2., (h + 720.) / 2.];
        (y < h && wide > 0).then_some(Sheet {
            pixels: plain,
            squares: None,
            area: [x / w, y / h, (x + wide as f32) / w, 1.],
            shift: 0.,
            opacity: 1.,
            zoom: 1.,
            inset: 0,
            revision: 1,
            damage: None,
            kind: Kind::Cover,
        })
    }

    /// Whether a page is on its way in or out.
    pub fn moving(&self) -> bool {
        self.fade.since.is_some() || self.fade.slides
    }

    /// Whether there is nothing to lay over the scene.
    pub fn blank(&self) -> bool {
        self.sheets().next().is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ticks the menu takes to open, and to close.
    const IN: u64 = TURNS + GROWTH;
    const OUT: u64 = TURNS;

    fn camp() -> View {
        View::Camp(super::super::camp::tests::menu_fixture())
    }

    fn page() -> View {
        View::Title {
            row: 0,
            rows: vec!["New Game".into()],
            help: String::new(),
            audio: false,
            levels: None,
        }
    }

    /// Whether each sheet is a held page, and how much of it is on show.
    fn shown(ui: &Ui) -> Vec<(bool, f32)> {
        let part = |s: &Sheet| {
            let area = |[l, t, r, b]: [f32; 4]| (r - l) * (b - t);
            let of = |s: Squares| s.areas().map(area).sum();
            s.squares.map_or(1., of)
        };
        ui.sheets()
            .map(|s| (s.kind == Kind::Held, part(&s)))
            .collect()
    }

    /// Draw every tick up to `tick`, as in play.
    fn run(ui: &mut Ui, view: &View, tick: u64) {
        for at in ui.fade.tick + 1..=tick {
            ui.update(view, at, None);
        }
    }

    fn alone(ui: &Ui) -> bool {
        shown(ui) == [(false, 1.)]
    }

    #[test]
    fn the_menu_fades_both_ways_without_repainting() {
        // 5:3 has a margin outside the canvas, which fades with the rest.
        for aspect in [1.6, 5. / 3., 16. / 9.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            let camp = camp();
            ui.update(&View::Hidden, 1, None);
            assert!(ui.blank());
            let mut last = 0.;
            for tick in 2..2 + IN {
                ui.update(&camp, tick, None);
                let [(false, now)] = shown(&ui)[..] else {
                    panic!()
                };
                assert!(now > last && now - last < 0.08);
                last = now;
            }
            ui.update(&camp, 2 + IN, None);
            assert!(alone(&ui));
            let menu = ui.layer().clone();
            last = 1.;
            for tick in 50..50 + OUT {
                ui.update(&View::Hidden, tick, None);
                let [(true, now)] = shown(&ui)[..] else {
                    panic!()
                };
                assert!(now <= last && last - now < 0.17);
                assert!(ui.sheets().next().unwrap().pixels.data() == menu.data());
                last = now;
            }
            ui.update(&View::Hidden, 50 + OUT, None);
            assert!(ui.blank());
        }
    }

    #[test]
    fn a_page_slides_over_the_scene_without_squares() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        ui.update(&View::Hidden, 1, None);
        for (tick, at, left, right) in [(2, 0.25, 0., 0.75), (3, 0., 0., 1.), (4, -0.25, 0.25, 1.)]
        {
            ui.glide = Some(at);
            ui.update(&camp(), tick, None);
            let sheets: Vec<_> = ui.sheets().collect();
            assert_eq!(sheets.len(), 1);
            assert!(sheets[0].squares.is_none() && sheets[0].shift == at);
            assert_eq!(sheets[0].area, [left, 0., right, 1.]);
        }
        ui.glide = None;
        ui.update(&View::Hidden, 5, None);
        assert!(ui.blank() && !ui.moving());
    }

    #[test]
    fn the_squares_follow_those_of_the_game() {
        let areas = |at, grows, late| -> Vec<_> { Squares { at, grows, late }.areas().collect() };
        // As measured on its screen, 400 wide: 9 of 66 at first, 4 more each
        // tick, and the next two after 2 ticks.
        assert_eq!(areas(0, true, false).len(), 1);
        for (at, size) in [(0, 9.), (2, 17.), (8, 41.), (12, 57.), (14, 66.)] {
            let [l, t, r, b] = *areas(at, true, false).last().unwrap();
            let first = areas(at, true, false)
                .into_iter()
                .find(|a| a[0] < 0.17 && a[3] > 0.75)
                .unwrap();
            assert!((((first[2] - first[0]) * 396.) - size).abs() < 1.1, "{at}");
            assert!(l < r && t < b);
        }
        assert_eq!(areas(2, true, false).len(), 3);
        // Then whole ones go, from the same corner.
        assert_eq!(areas(0, false, true).len(), 23);
        assert_eq!(areas(1, false, true).len(), 23);
        assert_eq!(areas(2, false, true).len(), 21);
        assert_eq!(areas(TURNS - 1, false, true), [[5. / 6., 0., 1., 0.25]]);
        assert!(areas(TURNS, false, true).is_empty());
        // Nothing shows between them once they are there.
        let all = areas(TURNS + GROWTH, true, false);
        assert_eq!(all.len(), 24);
        assert!(all[..5].iter().zip(&all[1..]).all(|(a, b)| a[2] == b[0]));
        assert!(all[..18].iter().zip(&all[6..]).all(|(a, b)| a[3] == b[1]));
    }

    #[test]
    fn a_held_up_frame_does_not_skip_the_way_in() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        ui.update(&View::Hidden, 100, None);
        ui.update(&camp(), 101, None);
        ui.update(&camp(), 109, None);
        let [(false, a)] = shown(&ui)[..] else {
            panic!()
        };
        assert!(a < 0.1, "{a}");
    }

    #[test]
    fn the_menu_stays_over_its_pages_while_either_leaves() {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        ui.density(1.5);
        let (camp, page) = (camp(), page());
        run(&mut ui, &camp, 1);
        run(&mut ui, &camp, 40);
        assert!(alone(&ui));
        let menu = ui.layer().clone();
        // The page is there from the first step, and the menu sweeps off it.
        run(&mut ui, &camp, 49);
        run(&mut ui, &page, 50);
        let [(false, 1.), (true, a)] = shown(&ui)[..] else {
            panic!()
        };
        assert!(a > 0.9 && a < 1.);
        let held = ui.sheets().last().unwrap();
        assert!(held.pixels.data() == menu.data() && held.zoom == 1.5);
        run(&mut ui, &page, 50 + OUT);
        assert!(alone(&ui));
        let last = ui.layer().clone();
        // Back again: the page waits beneath until the menu hides it.
        run(&mut ui, &page, 79);
        run(&mut ui, &camp, 80);
        let [(true, 1.), (false, a)] = shown(&ui)[..] else {
            panic!()
        };
        assert!(a > 0. && a < 0.1);
        let held = ui.sheets().next().unwrap();
        assert!(held.pixels.data() == last.data() && held.zoom == 1.5);
        run(&mut ui, &camp, 80 + OUT);
        assert!(alone(&ui));
    }

    #[test]
    fn a_menu_turned_back_goes_on_from_where_it_was() {
        let strength = |ui: &Ui| shown(ui).last().unwrap().1;
        for other in [View::Hidden, page()] {
            let mut ui = Ui::new(None, 1.6).unwrap();
            let camp = camp();
            run(&mut ui, &other, 21);
            run(&mut ui, &camp, 22);
            run(&mut ui, &camp, 25);
            let before = strength(&ui);
            run(&mut ui, &other, 26);
            assert!((strength(&ui) - before).abs() < 0.17);
            run(&mut ui, &other, 60);
            run(&mut ui, &camp, 70);
            run(&mut ui, &camp, 90);
            run(&mut ui, &other, 100);
            run(&mut ui, &other, 103);
            let before = strength(&ui);
            run(&mut ui, &camp, 104);
            assert!((strength(&ui) - before).abs() < 0.17);
        }
    }

    #[test]
    fn only_a_change_of_page_fades() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut menu = super::super::camp::tests::menu_fixture();
        run(&mut ui, &View::Camp(menu.clone()), 1);
        run(&mut ui, &View::Camp(menu.clone()), 40);
        menu.row += 1;
        run(&mut ui, &View::Camp(menu.clone()), 41);
        assert!(alone(&ui));
        // The buttons of another row come in by themselves.
        menu.parent = "Item";
        run(&mut ui, &View::Camp(menu.clone()), 41);
        assert!(alone(&ui));
        // What is equipped takes the place of the stock.
        menu.parent = "Equip";
        run(&mut ui, &View::Camp(menu.clone()), 42);
        assert!(ui.leaving());
        run(&mut ui, &View::Camp(menu), 42 + GONE + THERE);
        assert!(alone(&ui));
        run(&mut ui, &page(), 60);
        run(&mut ui, &page(), 90);
        ui.update(&View::Actions(vec![Action(Pad::A, "OK")]), 91, None);
        assert!(alone(&ui));
    }

    #[test]
    fn only_what_changes_goes_and_comes() {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        let rail = |parent| {
            let mut menu = super::super::camp::tests::menu_fixture();
            menu.parent = parent;
            View::Camp(menu)
        };
        let skills = View::Shop(crate::shop::Shop::default());
        let commands = super::super::camp::COMMAND_TOP;
        let View::Camp(c) = &camp() else {
            unreachable!()
        };
        let middle = super::super::camp::middle(c);
        let at = |y: i32| (y + 24) as f32 / 768.;
        for (from, to, rows) in [
            (camp(), rail("Equip"), [at(middle), at(commands)]),
            (rail("Equip"), camp(), [at(middle), at(commands)]),
            (camp(), skills.clone(), [0., 1.]),
            (skills, camp(), [0., 1.]),
        ] {
            ui.fade = Fade::default();
            run(&mut ui, &from, 1);
            run(&mut ui, &from, 60);
            assert!(alone(&ui));
            let before = ui.layer().clone();
            let mut last = 0.;
            for tick in 61..61 + GONE + THERE {
                run(&mut ui, &to, tick);
                let sheets: Vec<_> = ui.sheets().collect();
                let (page, cover) = (&sheets[0], sheets.last().unwrap());
                // One page at a time, and none while either is plain to see.
                let leaving = tick < 61 + GONE;
                // The buttons below are the next ones from the start.
                let next: Vec<_> = sheets[1..sheets.len() - 1]
                    .iter()
                    .map(|s| (s.kind, s.area))
                    .collect();
                let below = (Kind::Page, [0., rows[1], 1., 1.]);
                assert_eq!(next, vec![below; usize::from(leaving && rows[1] < 1.)]);
                assert_eq!(page.kind == Kind::Held, leaving);
                assert!(!leaving || page.pixels.data() == before.data());
                assert_eq!(
                    (cover.kind, cover.area),
                    (Kind::Cover, [0., rows[0], 1., rows[1]])
                );
                assert!((cover.opacity - last).abs() < 0.17, "{tick}");
                assert_eq!(cover.opacity == 1., tick == 61 + GONE);
                last = cover.opacity;
            }
            run(&mut ui, &to, 61 + GONE + THERE);
            assert!(alone(&ui) && !ui.moving());
        }
        // Another page chosen meanwhile comes instead, without a jump.
        ui.fade = Fade::default();
        run(&mut ui, &camp(), 1);
        run(&mut ui, &camp(), 60);
        run(&mut ui, &rail("Equip"), 62);
        run(&mut ui, &rail("Quest"), 63);
        let cover = ui.sheets().last().unwrap();
        assert_eq!((cover.opacity, cover.area[1]), (veil(2), at(middle)));
        run(&mut ui, &rail("Quest"), 61 + GONE + THERE);
        assert!(alone(&ui));
    }

    #[test]
    fn a_closed_page_is_seen_leaving_when_nothing_follows_it() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let list = View::Choice {
            opening: false,
            held: None,
            battle: false,
            elevator: None,
            rows: vec!["Yes".into(), "No".into()],
            row: 0,
            keys: vec![],
            help: Default::default(),
        };
        for tick in 1..=20 {
            ui.animation[0] |= ui.popups.sample(&list, tick);
            ui.update(&list, tick, None);
        }
        let mut seen = 0;
        for tick in 21..=40 {
            ui.animation[0] |= ui.popups.sample(&View::Hidden, tick);
            ui.update(&View::Hidden, tick, None);
            seen += u32::from(!ui.blank());
        }
        assert!((10..=12).contains(&seen), "{seen}");
        assert!(ui.blank());
    }

    #[test]
    fn a_page_the_game_leaves_goes_before_the_next_is_there() {
        use crate::camp::Parting;
        let mut ui = Ui::new(None, 1.6).unwrap();
        let camp = View::Camp(super::super::camp::tests::menu_fixture());
        let next = View::Shop(crate::shop::Shop::default());
        let blank = |ui: &Ui| ui.sheets().last().unwrap().opacity == 1.;
        run(&mut ui, &camp, 60);
        assert!(alone(&ui));
        ui.parting = Some(Parting::Whole);
        run(&mut ui, &camp, 61 + LAG);
        assert!(!blank(&ui));
        // The backdrop stays for as long as the next page takes.
        run(&mut ui, &camp, 61 + LAG + GONE);
        for tick in 62 + LAG + GONE..90 {
            run(&mut ui, &camp, tick);
            assert!(blank(&ui), "{tick}");
        }
        ui.parting = None;
        run(&mut ui, &next, 90 + THERE);
        assert!(alone(&ui));
        // One that stays after all comes back.
        ui.parting = Some(Parting::Whole);
        run(&mut ui, &next, 130);
        assert!(blank(&ui));
        ui.parting = None;
        run(&mut ui, &next, 132 + THERE);
        assert!(alone(&ui));
    }

    #[test]
    fn the_skills_come_in_from_the_page_of_whom_they_are_used_on() {
        let mut target = crate::ui::camp::tests::menu_fixture();
        target.parent = "Use skill";
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        for tick in 1..40 {
            ui.update(&View::Camp(target.clone()), tick, None);
        }
        assert!(!ui.leaving());
        let skills = View::Skills(Default::default());
        ui.update(&skills, 40, None);
        assert!(ui.leaving());
        for tick in 41..80 {
            ui.update(&skills, tick, None);
        }
        assert!(!ui.leaving() && ui.cover().is_none());
    }

    #[test]
    fn the_menus_keys_do_not_outlive_it() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut menu = super::super::camp::tests::menu_fixture();
        menu.keys = vec![Action(Pad::A, "OK"), Action(Pad::X, "Sort")];
        let left = View::Actions(vec![Action(Pad::X, "Sort")]);
        ui.popups.sample(&View::Camp(menu), 1);
        ui.popups.sample(&left, 2);
        ui.actions(&[Action(Pad::X, "Sort")]);
        assert!(ui.hits.is_empty());
        // A page that really has the key gets it back.
        assert!(ui.popups.sample(&left, 100));
        ui.actions(&[Action(Pad::X, "Sort")]);
        assert_eq!(ui.hits.len(), 1);
    }
}
