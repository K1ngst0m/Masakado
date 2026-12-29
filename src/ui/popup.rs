//! Boxes and pages that slide or fade in and out, as they do on the lower
//! screen. One step is one guest display tick.
use super::*;
use crate::shop::{Menu, Quote};

/// How far a page travels, in steps of the grid.
pub(super) const TRAVEL: f32 = 240.;
const LEAVE: u64 = 8;

/// How far something has opened.
#[derive(Clone, Copy, Default)]
pub(super) struct Slide {
    open: bool,
    level: u32,
    tick: u64,
}

impl Slide {
    /// Pass every tick. True while there is a step to repaint.
    fn sample(&mut self, open: bool, full: u32, tick: u64) -> bool {
        let passed = tick.saturating_sub(self.tick).min(full.into()) as u32;
        self.tick = tick;
        if open != self.open {
            self.open = open;
            self.level = self.level.min(full);
            return true;
        }
        let old = self.level;
        self.level = if open {
            (old + passed).min(full)
        } else {
            old.saturating_sub(passed)
        };
        old != self.level
    }

    /// A still picture was never sampled, so there everything is settled.
    pub(super) fn level(self, open: bool, full: u32) -> u32 {
        match open {
            _ if open == self.open => self.level.min(full),
            true => full,
            false => 0,
        }
    }
}

/// What stands alone on the page.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Kind {
    #[default]
    Other,
    Home,
    Goods,
    Town,
    Answers,
    Files,
}

impl Kind {
    fn of(view: &View) -> Self {
        match view {
            View::Shop(v) if v.equipment => Self::Other,
            View::Shop(v) if v.tag == "shop_home" => Self::Home,
            View::Shop(_) => Self::Goods,
            View::Town(_) => Self::Town,
            View::Files { .. } => Self::Files,
            View::Choice {
                battle: false,
                keys,
                ..
            } if !keys.iter().any(|a| a.1 == "Quest") => Self::Answers,
            _ => Self::Other,
        }
    }

    pub(super) fn full(self) -> u32 {
        match self {
            Self::Town => Popups::TOWN,
            _ => Popups::PAGE,
        }
    }
}

/// The picture of a page that has closed.
struct Ghost {
    pixels: Pixmap,
    at: [i32; 2],
    zoom: f32,
    since: u64,
    travel: f32,
}

/// A menu over a list, and the part of the list it dims.
#[derive(Clone)]
pub(super) struct Hung {
    pub menu: Menu,
    pub at: [i32; 3],
    pub shade: Box2,
}

impl Hung {
    pub fn area(&self) -> Box2 {
        let [x, y, step] = self.at;
        let rows = self.menu.rows.len() as i32;
        [x - 20, y - 4, 450, 44 + rows * step]
    }
}

#[derive(Default)]
pub(super) struct Popups {
    kind: Kind,
    page: Slide,
    ghost: Option<Ghost>,
    // Where the page on the canvas may be lifted off it.
    frame: Option<Box2>,
    pub number: Slide,
    pub total: Slide,
    pub menu: Slide,
    // The speech box and the question over the apps.
    pub talk: Slide,
    pub ask: Slide,
    pub asked: Option<(Vec<String>, usize)>,
    // The last ones shown, to paint them while they leave.
    pub counted: Option<(shop::Lower, Quote)>,
    pub hung: Option<Hung>,
    // Keys of the last list of goods. The game shows them a moment longer
    // than the list.
    pub shut: Vec<Action>,
    // Keys of the Camp menu, and until when the game may still show them.
    pub left: Vec<Action>,
    until: u64,
}

/// How much shows at `y` of a list whose rows drop in one after another,
/// under a title that ends at `head`.
pub(super) fn dropped(level: f32, head: f32, step: f32, rows: usize, y: f32) -> f32 {
    let row = ((y - head) / step).floor().min(rows as f32 - 1.);
    if row < 0. {
        (level / 2.).min(1.)
    } else {
        ((level - 2. * row) / 4.).clamp(0., 1.)
    }
}

impl Popups {
    pub const PAGE: u32 = 10;
    pub const TOWN: u32 = 16;
    pub const NUMBER: u32 = 8;
    pub const SORT: u32 = 14;
    pub const TALK: u32 = 8;
    const KEYS: u64 = 60;

    pub(super) fn sample(&mut self, view: &View, tick: u64) -> bool {
        let kind = Kind::of(view);
        let mut changed = self.ghost.is_some();
        if kind != self.kind {
            self.kind = kind;
            self.page = Slide {
                tick,
                ..Slide::default()
            };
        }
        changed |= self.page.sample(kind != Kind::Other, kind.full(), tick);
        if let View::Camp(c) = view {
            self.until = tick + Self::KEYS;
            if !c.keys.is_empty() {
                let own = |a: &&Action| !matches!(a.0, Pad::A | Pad::B);
                self.left = c.keys.iter().filter(own).cloned().collect();
            }
        } else if tick > self.until && !self.left.is_empty() {
            self.left.clear();
            changed = true;
        }
        let goods = match view {
            View::Shop(v) if kind == Kind::Goods => Some(v),
            _ => None,
        };
        match view {
            View::Shop(v) if kind == Kind::Goods => {
                if !v.keys.is_empty() {
                    let own = |a: &&Action| !matches!(a.0, Pad::A | Pad::B);
                    self.shut = v.keys.iter().filter(own).cloned().collect();
                }
            }
            View::Actions(keys) if keys.iter().any(|a| self.shut.contains(a)) => (),
            View::Hidden => (),
            _ => self.shut.clear(),
        }
        if let View::Apps(v) = view {
            changed |= self.talk.sample(v.speaking, Self::TALK, tick);
            changed |= self.ask.sample(v.confirm.is_some(), Self::TALK, tick);
            if v.confirm.is_some() {
                self.asked.clone_from(&v.confirm);
            }
        } else {
            self.talk = Slide::default();
            self.ask = Slide::default();
            self.asked = None;
        }
        let sorting = match view {
            View::Apps(v) => v.sort.is_some(),
            View::Inventory(v) => v.sort.is_some(),
            _ => false,
        };
        if goods.is_none() {
            self.number = Slide::default();
            // Those over the apps and items go at once.
            if !sorting {
                self.menu = Slide::default();
            }
        }
        let listed = goods.filter(|v| !(v.fitting && v.message()));
        let counted = listed.is_some_and(|v| v.quote.is_some());
        let total = counted && listed.is_some_and(|v| v.tag == "shop_quantity");
        let full = match goods {
            Some(v) if v.tag == "shop_sort" => Self::SORT,
            None => Self::SORT,
            _ => Self::PAGE,
        };
        changed |= self.number.sample(counted, Self::NUMBER, tick);
        changed |= self.total.sample(total, Self::NUMBER, tick);
        changed |= self.menu.sample(
            sorting || goods.is_some_and(|v| v.menu.is_some()),
            full,
            tick,
        );
        changed
    }

    /// Steps the current page has opened, of `full`.
    pub(super) fn opened(&self, kind: Kind) -> u32 {
        if self.kind == kind {
            self.page.level(true, kind.full())
        } else {
            kind.full()
        }
    }

    /// Whether a page will still be leaving at `tick`.
    pub(super) fn going(&self, view: &View, tick: u64) -> bool {
        let since = self.ghost.as_ref().map(|g| g.since);
        self.leaving(view) && since.is_some_and(|since| tick.saturating_sub(since) < LEAVE)
    }

    /// Whether a page is still leaving, which needs a sharp canvas.
    pub(super) fn leaving(&self, view: &View) -> bool {
        self.ghost.is_some() && matches!(view, View::Actions(_) | View::Hidden)
    }
}

impl Ui {
    /// Keep the picture of a page that `view` has replaced. Call it before
    /// the canvas is cleared.
    pub(super) fn retire_page(&mut self, view: &View, tick: u64) {
        let fresh = |g: &Ghost| tick.saturating_sub(g.since) < LEAVE;
        self.popups.ghost = self.popups.ghost.take().filter(fresh);
        let frame = self.popups.frame.take();
        // Other pages fill the screen, or have their own way in.
        let room = matches!(
            view,
            View::Actions(_) | View::Hidden | View::Shop(_) | View::Town(_) | View::Choice { .. }
        );
        if !room {
            self.popups.ghost = None;
            return;
        }
        // Without samples there is no telling how long it has been.
        let sampled = self.popups.page.tick != 0;
        let before = Kind::of(&self.previous);
        let replaced = before != Kind::Other && before != Kind::of(view);
        let Some(frame) = frame.filter(|_| sampled && replaced) else {
            return;
        };
        let zoom = self.canvas.zoom;
        let [x, y, w, h] = place(frame, zoom);
        let (r, b) = (
            (x + w).min(self.canvas.width() as i32),
            (y + h).min(self.canvas.height() as i32),
        );
        let (x, y) = (x.max(0), y.max(0));
        let area = tiny_skia::IntRect::from_ltrb(x, y, r, b);
        self.popups.ghost = area
            .and_then(|area| self.canvas.pixels.clone_rect(area))
            .map(|pixels| Ghost {
                pixels,
                at: [x, y],
                zoom,
                since: tick,
                // The town dims with its scene.
                travel: if before == Kind::Town { 0. } else { TRAVEL },
            });
    }

    pub(super) fn paint_leaving(&mut self, tick: u64) {
        let zoom = self.canvas.zoom;
        let Some(ghost) = self.popups.ghost.as_ref().filter(|g| g.zoom == zoom) else {
            return;
        };
        let gone = tick.saturating_sub(ghost.since) as f32 / LEAVE as f32;
        let [x, y] = ghost.at;
        self.canvas.pixels.draw_pixmap(
            x - (gone * ghost.travel * zoom).round() as i32,
            y,
            ghost.pixels.as_ref(),
            &PixmapPaint {
                opacity: (1. - gone).clamp(0., 1.),
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
    }

    /// Remember which part of the page to lift off when it closes.
    pub(super) fn frame_page(&mut self, [x, y, w, h]: Box2) {
        let [l, t, r, b] = self
            .popups
            .frame
            .map_or([x, y, x + w, y + h], |[l, t, w, h]| {
                [l.min(x), t.min(y), (l + w).max(x + w), (t + h).max(y + h)]
            });
        self.popups.frame = Some([l, t, r - l, b - t]);
    }

    /// Paint a page that comes in from the right.
    pub(super) fn enter_page(&mut self, kind: Kind, area: Box2, paint: impl FnOnce(&mut Self)) {
        self.frame_page(area);
        let part = self.popups.opened(kind) as f32 / kind.full() as f32;
        self.slide_in(area, part, paint);
    }

    pub(super) fn slide_in(
        &mut self,
        [x, y, _, h]: Box2,
        part: f32,
        paint: impl FnOnce(&mut Self),
    ) {
        let clip = [x, y, 1280 - x, h];
        self.popup(clip, (1. - part) * TRAVEL, |_| part, paint);
    }

    /// Paint something `right` of its place, and as strong as `shown` says
    /// for each height. Nothing lands outside `clip`. Clicks keep the place
    /// it settles in.
    pub(super) fn popup(
        &mut self,
        clip: Box2,
        right: f32,
        shown: impl Fn(f32) -> f32,
        paint: impl FnOnce(&mut Self),
    ) {
        let settled = |y: i32| shown(y as f32) >= 1.;
        if right == 0. && settled(clip[1]) && settled(clip[1] + clip[3] - 1) {
            return paint(self);
        }
        let (width, height) = (self.canvas.width(), self.canvas.height());
        let zoom = self.canvas.zoom;
        let empty = Pixmap::new(width, height).unwrap();
        let base = std::mem::replace(&mut self.canvas.pixels, empty);
        self.canvas.shift = [(right * zoom).round() as i32, 0];
        paint(self);
        self.canvas.shift = [0; 2];
        let layer = std::mem::replace(&mut self.canvas.pixels, base);
        let [x, y, w, h] = place(clip, zoom);
        let (l, r) = (x.max(0) as usize, (x + w).clamp(0, width as i32) as usize);
        let (t, b) = (y.max(0) as usize, (y + h).clamp(0, height as i32) as usize);
        let stride = width as usize * 4;
        for row in t..b {
            let part = shown((row as f32 + 0.5) / zoom).clamp(0., 1.);
            let part = (part * 255.).round() as u32;
            if part == 0 || l >= r {
                continue;
            }
            let span = row * stride + l * 4..row * stride + r * 4;
            let over = layer.data()[span.clone()].chunks_exact(4);
            let under = self.canvas.pixels.data_mut()[span].chunks_exact_mut(4);
            for (d, s) in under.zip(over).filter(|(_, s)| s[3] != 0) {
                let rest = 255 - (u32::from(s[3]) * part + 127) / 255;
                for (d, s) in d.iter_mut().zip(s) {
                    let v = (u32::from(*s) * part + u32::from(*d) * rest + 127) / 255;
                    *d = v.min(255) as u8;
                }
            }
        }
    }

    /// How far row `i` of a menu is raised. A menu on its way out stays as
    /// it was.
    pub(super) fn row_lift(&self, i: usize) -> f32 {
        match self.still {
            Some(row) => f32::from(u8::from(row == i)),
            None => self.motion.lift(i),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_opens_and_closes_a_step_at_a_time() {
        let mut s = Slide::default();
        assert_eq!((s.level(true, 8), s.level(false, 8)), (8, 0));
        s.sample(false, 8, 10);
        assert!(s.sample(true, 8, 11));
        for n in 1..=8 {
            assert!(s.sample(true, 8, 11 + n));
            assert_eq!(s.level(true, 8), n as u32);
        }
        assert!(!s.sample(true, 8, 20));
        assert!(s.sample(false, 8, 21));
        assert!(s.sample(false, 8, 25));
        assert_eq!(s.level(false, 8), 4);
        assert!(s.sample(false, 8, 40));
        assert!(!s.sample(false, 8, 41));
    }

    #[test]
    fn a_popup_blends_inside_its_clip_and_settles_in_place() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let area = [100, 100, 40, 20];
        let paint = |ui: &mut Ui| ui.rect(area, 0xffffff, 255);
        let alpha = |ui: &Ui, x: u32, y: u32| ui.layer().pixel(x, y).unwrap().alpha();
        ui.popup([100, 100, 60, 20], 30., |_| 0.5, paint);
        assert_eq!(alpha(&ui, 110, 110), 0);
        assert_eq!(alpha(&ui, 140, 110), 128);
        assert_eq!(alpha(&ui, 165, 110), 0);
        ui.popup([100, 100, 60, 20], 0., |_| 1., paint);
        assert_eq!(alpha(&ui, 101, 110), 255);
        assert_eq!(ui.canvas.shift, [0, 0]);
    }
}
