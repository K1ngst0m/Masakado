//! IV's battle card is assembled in lower-screen pixels. Keep the mask,
//! diagonal gauge cutouts, face crop and level inset on the same grid.
use super::*;
use crate::{battle::Battle, pages::Hero};
use sharp::{Patch, Source};

const W: i32 = 110;
const H: i32 = 183;
const STEP: i32 = W + 3;
const LEFT: i32 = 24;
// The guest's own card, all 169 rows of it, at the same width.
const FULL_H: i32 = 242;
const LIST_ROW: i32 = 23;
// Display ticks before a list shows, while the game's highlight moves to whose
// it is. Its rows then fade in from the top, each a little after the last.
const LIST_HOLD: i64 = 8;
const ROW_LAG: i64 = 2;
const ROW_FADE: i64 = 6;
// By this tick even a full list, and its chosen row, are in.
pub(super) const LIST_SETTLED: u64 = (LIST_HOLD + 6 * ROW_LAG + ROW_FADE) as u64;
// A command menu can be reported closed for a moment while it changes rows.
const MENU_HOLD: u8 = 6;
// Display ticks a card takes to change length.
pub(super) const GROW: u8 = 12;

// Anchor the frame, vitals, hit regions and slide to one formation.
// The partner gauge sits above the row without displacing the cards.
#[derive(Clone, Copy)]
pub(super) struct Formation {
    pub(super) partner_y: Option<i32>,
    base: i32,
    height: i32,
    // Rows off the bottom while the guest has its cards cut short.
    cut: i32,
}

impl Formation {
    pub(super) fn new(bottom: i32, partner: bool) -> Self {
        // The short partner gauge fits above the first two portraits. Keep
        // the full row low, with room for the active card's lift and glow.
        Self {
            partner_y: partner.then_some(bottom - H - 48),
            base: bottom,
            height: H,
            cut: 0,
        }
    }

    // As on the guest: the tops stay put and the bottoms come up.
    fn cut_short(mut self, rows: i32) -> Self {
        self.cut = rows;
        self
    }

    pub(super) fn full_length(mut self, on: bool) -> Self {
        if on {
            self.partner_y = self.partner_y.map(|y| y - (FULL_H - self.height));
            self.height = FULL_H;
        }
        self
    }

    fn partner_bounds(self, left: u16, width: u32, height: u32) -> Box2 {
        let [x, y, _, h] = self.bounds(0, 0);
        let portrait_h = h - 55;
        let portrait_w = (portrait_h * width as i32 + height as i32 / 2) / height as i32;
        // The native entrance starts partly off-screen at x296. Remap
        // that point to the last position that fits inside our party.
        let travel = 3 * STEP + W - portrait_w;
        [
            x + i32::from(left) * travel / 296,
            y + 55,
            portrait_w,
            portrait_h,
        ]
    }

    // Leave a gap for the border and keep the footer inside the full row.
    fn list_hint(self) -> Option<Box2> {
        if self.cut != FULL_H - H {
            return None;
        }
        let [left, top, _, h] = self.bounds(0, 0);
        let [right, _, w, _] = self.bounds(3, 0);
        Some([left - 2, top + h + 4, right + w - left + 4, self.cut - 4])
    }

    pub(super) fn bounds(self, slot: usize, lift: i32) -> Box2 {
        let y = self.base - self.height - lift;
        [LEFT + STEP * slot as i32, y, W, self.height - self.cut]
    }
}

// The stock indices are cleared before the knockout fade. Remember only
// fallen allies, never their target areas, turn order or commands.
#[derive(Default)]
pub(super) struct Departing {
    last: [Option<Hero>; 4],
    alpha: [u8; 4],
    history: [[u8; 4]; 4],
}
impl Departing {
    pub(super) fn sample(
        &mut self,
        view: &View,
        m: &zakuro_core::memory::Memory,
        frame: u64,
    ) -> bool {
        let View::Battle(b) = view else {
            *self = Self::default();
            return false;
        };
        self.advance(b, frame, |slot| {
            let base = crate::game::ptr(m, 0x439ca8)?;
            let alpha = f32::from_bits(m.plain_read32(base + 0x2e78 + 0x8c * slot as u32)?);
            (0.0..=1.0)
                .contains(&alpha)
                .then_some((255. * alpha).round() as u8)
        })
    }

    fn advance(&mut self, b: &Battle, frame: u64, opacity: impl Fn(usize) -> Option<u8>) -> bool {
        let old = self.alpha;
        for slot in 1..4 {
            if let Some((_, h)) = b.members.iter().find(|(i, _)| *i == slot) {
                self.alpha[slot] = 0;
                if h.hp != 0 {
                    self.last[slot] = None;
                } else if self.last[slot]
                    .as_ref()
                    .is_none_or(|prev| prev.unit != h.unit)
                {
                    let mut ko = h.clone();
                    ko.ailments = 0;
                    ko.smirk = false;
                    self.last[slot] = Some(ko);
                    self.history[slot].fill(255);
                }
            } else if self.last[slot].is_some() {
                let a = opacity(slot).unwrap_or(0);
                // An unchanged opaque sprite can belong to a different task.
                let tick = frame as usize % 4;
                let shown = std::mem::replace(&mut self.history[slot][tick], a);
                if shown == 0 || a == 255 && self.alpha[slot] != 0 {
                    self.last[slot] = None;
                    self.alpha[slot] = 0;
                } else {
                    self.alpha[slot] = shown;
                }
            }
        }
        old != self.alpha
    }
}

// The guest draws spell particles and hit flashes directly over its
// portraits, several ticks before publishing damage. Keep the desktop
// vitals, names and input, but sample that part of the live lower screen
// for enemy actions. Never read it for ordinary traversal or menus.
#[derive(Default)]
pub(super) struct Impacts {
    source: Option<zakuro_gpu::ScreenRef>,
    surface: Option<zakuro_core::Screen>,
    pub(super) changed: bool,
    // Whose command menu was last open.
    commander: Option<usize>,
    // The turn numbers as they stood under that menu.
    commanded_order: [Option<u16>; 4],
    // Who last picked an ally. Those casts leave every card lit on the guest.
    cast: Option<usize>,
    // Whether the last copy was taken with a command menu open.
    in_menu: bool,
    // The skill list as last shown, for the ticks its menu reads as closed.
    list: Vec<crate::battle::Entry>,
    // Whose card the guest shows bright, where its screen isn't otherwise
    // copied under a menu, and the next guest tick to refresh it.
    peek: Option<usize>,
    peek_due: u64,
    // Updates left before short cards may grow again.
    hold: u8,
}

// Whether the guest drew just what it drew before, which it does while a
// figure or a glow holds still.
fn same_sprites(a: &[zakuro_gpu::Sprite], b: &[zakuro_gpu::Sprite]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.corners == b.corners
                && a.uv == b.uv
                && a.color == b.color
                && a.additive == b.additive
                && a.number == b.number
                && std::sync::Arc::ptr_eq(&a.pixels, &b.pixels)
        })
}

fn read_rect(canvas: &[u8], [x, y, w, h]: Box2) -> Vec<u8> {
    let (x, y, w, h) = (x as usize, y as usize, w as usize, h as usize);
    canvas
        .chunks_exact(1280 * 4)
        .skip(y)
        .take(h)
        .flat_map(|row| &row[4 * x..4 * (x + w)])
        .copied()
        .collect()
}

fn write_rect(canvas: &mut [u8], [x, y, w, _]: Box2, pixels: &[u8]) {
    let (x, y, w) = (x as usize, y as usize, w as usize);
    for (row, from) in canvas
        .chunks_exact_mut(1280 * 4)
        .skip(y)
        .zip(pixels.chunks_exact(4 * w))
    {
        row[4 * x..4 * (x + w)].copy_from_slice(from);
    }
}

impl Ui {
    // Steps short cards toward their length. True when they moved.
    pub(super) fn resize_cards(&mut self, view: &View, tick: u64) -> bool {
        let steps = tick.saturating_sub(self.card_tick).min(u64::from(GROW)) as u8;
        self.card_tick = tick;
        let View::Battle(b) = view else {
            self.card_grow = GROW;
            return false;
        };
        let short = b.command_actor().is_some() || self.impacts.hold > 0;
        let old = self.card_grow;
        self.card_grow = if short {
            old.saturating_sub(steps)
        } else {
            old.saturating_add(steps).min(GROW)
        };
        old != self.card_grow
    }

    // Each sprite goes on the card it was drawn over on the guest, and on the
    // sharp copy of that art, so a flash doesn't turn the face soft.
    fn effect_sprites(&mut self, cards: [Box2; 4]) {
        let sprites = self.sprites.clone();
        // Canvas pixels to each of the guest's.
        let k = W as f32 / 77.;
        let mut all = Vec::new();
        // With full-length cards and the list to the side, the summon circle
        // runs off the bottom of the screen.
        let raised = !self.skills_on_portraits && self.full_length_cards;
        for sprite in sprites.iter() {
            if sprite.number {
                continue;
            }
            let middle = (sprite.corners[0][0] + sprite.corners[3][0]) / 2.;
            let slot = ((middle - 3.) / 79.).floor();
            if !(0.0..4.0).contains(&slot) {
                continue;
            }
            let [x, y, ..] = cards[slot as usize];
            let left = 3. + 79. * slot;
            // Only where a demon is arriving: hits and heals stay put.
            let summoning = self.vacated[slot as usize]
                .is_some_and(|since| self.tick.saturating_sub(since) < SUMMON_TICKS);
            let y = if raised && summoning {
                y - SUMMON_RAISE
            } else {
                y
            };
            let placed = super::sprites::Placed {
                sprite,
                corners: sprite
                    .corners
                    .map(|[gx, gy]| [x as f32 + (gx - left) * k, y as f32 + (gy - 2.) * k]),
                // A glow runs on past its card, as on the guest's screen.
                spills: true,
            };
            all.push(placed);
        }
        self.paint_placed(&all);
    }

    // The guest's own damage and recovery figures, moving as it moves them.
    // They slide across cards, so all are placed from the first one.
    fn number_sprites(&mut self, first: Box2) {
        let sprites = self.sprites.clone();
        let k = W as f32 / 77.;
        let mut all = Vec::new();
        for sprite in sprites.iter().filter(|s| s.number) {
            // The supporting fighter's word sits below the cards.
            if (sprite.corners[0][1] + sprite.corners[3][1]) / 2. > 170. {
                continue;
            }
            let placed = super::sprites::Placed {
                sprite,
                corners: sprite.corners.map(|[gx, gy]| {
                    [
                        first[0] as f32 + (gx - 3.) * k,
                        first[1] as f32 + (gy - 2.) * k,
                    ]
                }),
                spills: false,
            };
            all.push(placed);
        }
        self.paint_placed(&all);
    }

    // On the canvas, and on the sharp faces under it alike. Each buffer gets a
    // thread: a big glow over faces at full size is too much for one.
    fn paint_placed(&mut self, placed: &[super::sprites::Placed]) {
        use super::sprites::paint_all;
        if placed.is_empty() {
            return;
        }
        let canvas = self.canvas.data_mut();
        std::thread::scope(|threads| {
            for patch in &mut self.sharp {
                let [px, py, pw, ph] = patch.dest;
                let area = [px, py, pw, ph].map(|v| v as f32);
                if !placed.iter().any(|p| p.touches(area)) {
                    continue;
                }
                let painted = &mut patch.painted;
                threads.spawn(move || {
                    let origin = [px as f32, py as f32];
                    paint_all(painted, pw as usize, origin, [1., 1.], placed);
                });
                let source = &mut patch.source;
                threads.spawn(move || {
                    let pixels = std::sync::Arc::make_mut(&mut source.pixels);
                    let width = source.width as usize;
                    paint_all(pixels, width, source.origin, source.unit, placed);
                });
            }
            paint_all(canvas, 1280, [0., 0.], [1., 1.], placed);
        });
    }

    // Takes each finished card being swapped, and sets it that far down its
    // emptied place.
    fn drop_cards(&mut self, b: &Battle, formation: Formation) {
        for (i, _) in &b.members {
            let down = self.drop[*i];
            if down <= 0 {
                continue;
            }
            let area @ [x, y, w, h] = formation.bounds(*i, 0);
            self.finish_card(*i, area);
            let card = read_rect(self.canvas.data(), area);
            // Moving, it does without its sharp face.
            self.sharp.retain(|p| p.dest != area);
            write_rect(self.canvas.data_mut(), area, &vec![0; card.len()]);
            self.art
                .sprite(&mut self.canvas, "partypanel", 2, 0, [x, y, w, h], 0.55);
            self.card_frame(area);
            let mut place = read_rect(self.canvas.data(), area);
            let shift = down as usize * W as usize / 77;
            let opacity = 1. - down as f32 / super::swap::DEPTH as f32;
            super::swap::sink(&mut place, &card, w as usize, shift, opacity);
            write_rect(self.canvas.data_mut(), area, &place);
        }
    }

    // A returned demon has left the party while its card is still on screen.
    // It drops as a swapped one does. True while there is a card to show.
    fn returning_card(&mut self, slot: usize, formation: Formation) -> bool {
        let Some((h, order)) = self.worn[slot].clone() else {
            return false;
        };
        // The dead fade out where they are instead.
        let since = match h.hp {
            0 => None,
            _ => Some(*self.leaving[slot].get_or_insert(self.tick)),
        };
        // Go by the guest's card, or at its pace should that not be seen.
        let age = since.map_or(0, |since| self.tick.saturating_sub(since));
        let paced = age.saturating_sub(DROP_WAIT) as i32 * super::swap::DEPTH / DROP_TICKS;
        let down = self.drop[slot].max(paced);
        if since.is_none() || down >= super::swap::DEPTH {
            self.worn[slot] = None;
            self.leaving[slot] = None;
            return false;
        }
        let area @ [x, y, w, height] = formation.bounds(slot, 0);
        let place = read_rect(self.canvas.data(), area);
        self.card_panel(slot, area, &h, order, false, false, formation.height);
        self.finish_card(slot, area);
        if down > 0 {
            let card = read_rect(self.canvas.data(), area);
            self.sharp.retain(|p| p.dest != area);
            write_rect(self.canvas.data_mut(), area, &place);
            self.art.sprite(
                &mut self.canvas,
                "partypanel",
                2,
                0,
                [x, y, w, height],
                0.55,
            );
            self.card_frame(area);
            let mut under = read_rect(self.canvas.data(), area);
            let shift = down as usize * W as usize / 77;
            let opacity = 1. - down as f32 / super::swap::DEPTH as f32;
            super::swap::sink(&mut under, &card, w as usize, shift, opacity);
            write_rect(self.canvas.data_mut(), area, &under);
        }
        true
    }

    // A smirk's word and ring reach past their card, so they go on once every
    // card and border is down.
    fn smirk_splashes(&mut self, b: &Battle, formation: Formation) {
        let k = W as f32 / 77.;
        for (i, _) in &b.members {
            let frame = self.feedback.visible.smirks[*i];
            let Some(splash) = self.smirk.as_ref().map(|art| art.splash(*i, frame)) else {
                return;
            };
            let [x, y, ..] = formation.bounds(*i, 0);
            let mut all = Vec::new();
            for sprite in &splash {
                let placed = super::sprites::Placed {
                    sprite,
                    corners: sprite
                        .corners
                        .map(|[gx, gy]| [x as f32 + gx * k, y as f32 + gy * k]),
                    spills: true,
                };
                all.push(placed);
            }
            self.paint_placed(&all);
        }
    }

    // Rows a card is short of its full length.
    fn card_cut(&self) -> i32 {
        if !self.skills_on_portraits || self.full_length_cards {
            return 0;
        }
        // At a steady rate, as the guest does it.
        (FULL_H - H) * i32::from(GROW - self.card_grow) / i32::from(GROW)
    }

    pub(super) fn list_help(&mut self, formation: Formation, help: &str) {
        let Some([x, y, w, h]) = formation.cut_short(self.card_cut()).list_hint() else {
            return;
        };
        if help.trim().is_empty() {
            return;
        }
        self.art
            .sprite(&mut self.canvas, "common", 0, 0, [x, y, w, h], 1.);
        let lines = help.lines().take(2).count() as i32;
        let start = y + (h - 24 * lines) / 2;
        for (i, line) in help.lines().take(2).enumerate() {
            self.iv_text([x + 12, start + 24 * i as i32, w - 24, 24], 0, line, 0.);
        }
    }

    pub fn impact_frame(&mut self, view: &View, system: &mut zakuro_core::System) {
        use zakuro_common::Screen::Bottom;
        static AGE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        // The guest's own effects, to go on our cards.
        let sprites = match view {
            View::Battle(_) => system.gpu.lower_sprites(),
            _ => Default::default(),
        };
        if !same_sprites(&sprites, &self.sprites) {
            self.impacts.changed = true;
        }
        self.guest_numbers |= sprites.iter().any(|s| s.number);
        self.sprites = sprites;
        let shake = match view {
            View::Battle(_) => shaken(system.gpu.lower_portraits()),
            _ => Default::default(),
        };
        if shake != self.shake {
            self.impacts.changed = true;
        }
        self.shake = shake;
        let drop = match view {
            View::Battle(_) => self.drops.follow(system.gpu.lower_portraits(), self.tick),
            _ => {
                // A fight starts with whoever is in it.
                self.faces = Default::default();
                self.vacated = Default::default();
                self.worn = Default::default();
                self.leaving = Default::default();
                self.emptied = Default::default();
                self.unseen_until = Default::default();
                self.guest_numbers = false;
                self.drops = Default::default();
                Default::default()
            }
        };
        if drop != self.drop || self.faces.waiting() || self.leaving.iter().any(Option::is_some) {
            self.impacts.changed = true;
        }
        self.drop = drop;
        let shrinking = self.skills_on_portraits && !self.full_length_cards && self.card_grow != 0;
        // Each fight starts by lighting whoever is first in its turn order. The
        // screens for choosing a demon don't end one.
        if !matches!(
            view,
            View::Battle(_) | View::Status(_) | View::RosterExit { .. } | View::Hidden
        ) {
            self.turn_fresh = true;
            self.had_order = false;
            self.actor_fix = None;
        }
        let actor_fix = self.actor_fix;
        let fx = &mut self.impacts;
        match view {
            View::Battle(b) if b.mode != 30 => {
                if let Some(actor) = b.command_actor() {
                    fx.commander = Some(
                        actor_fix
                            .filter(|(said, ..)| *said == actor)
                            .map_or(actor, |(.., shown)| shown),
                    );
                    fx.commanded_order = b.order;
                } else if b.order != fx.commanded_order {
                    // The numbers move on once that move is over. The same
                    // member can be next, and its list slides in before the
                    // menu is reported open.
                    fx.commander = None;
                }
            }
            _ => fx.commander = None,
        }
        match view {
            View::Battle(b)
                if b.command_actor().is_some()
                    && !(self.skills_on_portraits && !self.full_length_cards) =>
            {
                // A summon can change the actor between two draws. Base the
                // refresh on guest ticks so skipped draws do not extend it.
                if self.card_tick >= fx.peek_due {
                    fx.peek_due = self.card_tick + 8;
                    let shot = system
                        .upright_screen(Bottom, false)
                        .unwrap_or_else(|| system.read_screen_scaled(Bottom));
                    let shown = only_lit(&shot, b);
                    fx.changed |= fx.peek != shown;
                    fx.peek = shown;
                }
            }
            _ => (fx.peek, fx.peek_due) = (None, 0),
        }
        // As a battle ends the guest slides its row of cards off the screen,
        // one past another's place. Hold the last copy taken before that.
        if matches!(view, View::Battle(b) if b.mode == 39) {
            return;
        }
        // Keep short cards, and their copy, through such a gap.
        match view {
            View::Battle(b)
                if self.skills_on_portraits && !self.full_length_cards && b.mode != 30 =>
            {
                if b.command_actor().is_some() {
                    fx.hold = MENU_HOLD;
                } else if fx.hold > 0 {
                    fx.hold -= 1;
                    if fx.hold > 0 {
                        return;
                    }
                    fx.changed = true;
                }
            }
            _ => fx.hold = 0,
        }
        // Enemy actions, or one of ours once its command menu has closed. The
        // guest draws the next actor's menu before that menu is reported open,
        // so only the actor we just commanded qualifies.
        let commander = fx.commander;
        let on_cards = self.skills_on_portraits;
        let playing = |b: &Battle| {
            b.mode == 30
                || (b.mode != 4
                    && ordered_actor(b).is_some_and(|a| {
                        // Only the plain menus, or the move we just chose. The
                        // next actor's menu slides in before it is reported
                        // open, with the guest's buttons under its short cards.
                        match b.command_actor() {
                            Some(_) => on_cards && list_menu(b),
                            None => !(on_cards && targeting(b)) && (b.auto || commander == Some(a)),
                        }
                    }))
        };
        if !matches!(view, View::Battle(b) if !b.members.is_empty() && playing(b)) {
            fx.source = None;
            AGE.store(0, std::sync::atomic::Ordering::Relaxed);
            fx.changed |= fx.surface.take().is_some();
            return;
        }
        let open = on_cards && matches!(view, View::Battle(b) if b.command_actor().is_some());
        // A menu's copy has short cards with buttons under them. The guest
        // still shows it just after the menu closes, so drop it and wait.
        if std::mem::replace(&mut fx.in_menu, open) && !open {
            fx.source = None;
            AGE.store(0, std::sync::atomic::Ordering::Relaxed);
            fx.changed |= fx.surface.take().is_some();
        }
        // The guest's short cards carry their level tag higher up than a card
        // still shrinking does. Ours stands alone until the two line up.
        let early = open && shrinking;
        if early {
            fx.changed |= fx.surface.take().is_some();
        }
        let key = system.direct_source(Bottom).map(|(source, _)| source);
        if key.is_some() && fx.source == key {
            return;
        }
        fx.source = key;
        // The long wait skips the enemy turn's flash. Our own lists need only a
        // few frames, or nothing shows them while we wait. Our own move needs
        // just long enough for the guest's cards to grow back to full length
        // and get their turn numbers, or its flash starts late and pops in.
        let wait = if open {
            // Its cards are still settling just after it opens.
            6
        } else if matches!(view, View::Battle(b) if b.mode == 30) {
            20
        } else {
            10
        };
        if AGE.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < wait || early {
            return;
        }
        let mut shot = system
            .upright_screen(Bottom, false)
            .unwrap_or_else(|| system.read_screen_scaled(Bottom));
        // Only the names and gauges along the top are looked at.
        let (rows, stride) = ((shot.2 / 5) as usize, shot.1 as usize * 4);
        let top = shot.0[..rows * stride].to_vec();
        shot = (top.into(), shot.1, rows as u32);
        // Average out the lettering's soft edges.
        while shot.1 >= 320 * 3 {
            shot = halve(&shot);
        }
        fx.surface = Some(shot);
        fx.changed = true;
    }

    // The copied screen, its width, and one card's name and gauges on it.
    fn guest_header(&self, slot: usize) -> Option<(&[u8], usize, [usize; 4])> {
        header_on(self.impacts.surface.as_ref()?, slot)
    }

    fn guest_undimmed(&self, slot: usize) -> bool {
        self.impacts
            .surface
            .as_ref()
            .is_some_and(|shot| undimmed_on(shot, slot))
    }

    // Lights our own name and gauges the way the guest lights its header,
    // without copying its lettering.
    fn impact_header(&mut self, slot: usize, [x, y, w, _]: Box2) -> bool {
        let Some((pixels, width, rect)) = self.guest_header(slot) else {
            return false;
        };
        let guest = mean(pixels, width, rect);
        let area = [x, y, w, 56].map(|v| v.max(0) as usize);
        let ours = mean(self.canvas.data(), 1280, area);
        let Some(shift) = flash_tint(guest, ours) else {
            return false;
        };
        tint(self.canvas.data_mut(), area.map(|v| v as i32), shift);
        true
    }
}

// Where a card's level tag sits.
fn tag_area([x, y, _, h]: Box2) -> Box2 {
    [x, y + h - 19, 54, 19]
}

// Half the width and height, each pixel the average of four.
fn halve((pixels, width, height): &zakuro_core::Screen) -> zakuro_core::Screen {
    let (w, h) = (width / 2, height / 2);
    let stride = *width as usize * 4;
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for rows in pixels.chunks_exact(stride * 2).take(h as usize) {
        let (top, bottom) = rows.split_at(stride);
        for (a, b) in top
            .chunks_exact(8)
            .zip(bottom.chunks_exact(8))
            .take(w as usize)
        {
            out.extend((0..4).map(|c| {
                let sum = [a[c], a[c + 4], b[c], b[c + 4]].map(u16::from);
                ((sum.iter().sum::<u16>() + 2) / 4) as u8
            }));
        }
    }
    (out.into(), w, h)
}

#[test]
fn halving_averages_each_block() {
    let block = vec![0, 0, 0, 255, 8, 8, 8, 255, 4, 4, 4, 255, 4, 4, 4, 255];
    let (pixels, width, height) = halve(&(block.into(), 2, 2));
    assert_eq!((&pixels[..], width, height), (&[4, 4, 4, 255][..], 1, 1));
}

// Adds `shift` to the colour of every canvas pixel in `area`.
fn tint(canvas: &mut [u8], area: Box2, shift: [i32; 3]) {
    let [x, y, w, h] = area.map(|v| v.max(0) as usize);
    for row in canvas.chunks_exact_mut(1280 * 4).skip(y).take(h) {
        for px in row[4 * x..4 * (x + w)].chunks_exact_mut(4) {
            for (c, d) in px[..3].iter_mut().zip(shift) {
                *c = (i32::from(*c) + d).clamp(0, 255) as u8;
            }
        }
    }
}

// How far the guest's card header is from ours when a flash or heal is on it:
// a shift in hue toward a light, or much brighter. Dimming differences are
// even greys, and nothing darker is a flash.
fn flash_tint(guest: [i32; 3], ours: [i32; 3]) -> Option<[i32; 3]> {
    let d = std::array::from_fn(|c| guest[c] - ours[c]);
    let [r, g, b]: [i32; 3] = d;
    let lit = r.max(g).max(b) > 10 && r.max(g).max(b) - r.min(g).min(b) > 10;
    (lit || (r + g + b) / 3 > 30).then_some(d)
}

// Picking an ally or an enemy, including the short lead-in.
fn targeting(b: &Battle) -> bool {
    matches!(b.mode, 18 | 19 | 34 | 35)
}

// The command row, the skill and item lists, and passing to the next member.
fn list_menu(b: &Battle) -> bool {
    matches!(b.mode, 1 | 8 | 10 | 23)
}

pub(super) const PULSE_PEAK: u8 = 16;

// How brightly the guest's outline shows, timed from its bottom screen: off,
// up, held, then a slower fade, about every two seconds.
pub(super) fn pulse(frame: u64) -> u8 {
    let t = (frame % 124) as u32;
    let peak = u32::from(PULSE_PEAK);
    (match t {
        0..8 => 0,
        8..44 => (t - 8) * peak / 36,
        44..60 => peak,
        _ => (124 - t) * peak / 64,
    }) as u8
}

/// How far the chosen command is brightened, in 256ths: a steady rise to 1.8
/// times its own green and a slower fall, brightest along with the outline.
/// The guest moves it every other tick.
pub(super) fn beat(frame: u64) -> u16 {
    let t = ((frame & !1) + 124 - 10) % 124;
    (if t < 42 {
        t * 205 / 42
    } else {
        (124 - t) * 205 / 82
    }) as u16
}

/// How far down the chosen command has dipped, in lower-screen pixels: a
/// quick bob every 34 ticks, on a clock of its own.
pub(super) fn dip(frame: u64) -> i32 {
    const DIPS: [i32; 17] = [3, 2, 2, 1, 1, 0, 0, 0, 0, 0, 0, 1, 1, 1, 2, 2, 2];
    DIPS[((frame / 2 + 9) % 17) as usize]
}

fn header_on(
    (pixels, width, height): &zakuro_core::Screen,
    slot: usize,
) -> Option<(&[u8], usize, [usize; 4])> {
    let (width, scale) = (*width as usize, *width as usize / 320);
    // Guest rows 2..41 sit above the portrait.
    let (left, right) = ((3 + slot * 79) * scale, (80 + slot * 79) * scale);
    (scale > 0 && right <= width && *height as usize >= 41 * scale).then_some((
        pixels,
        width,
        [left, 2 * scale, right - left, 39 * scale],
    ))
}

// The guest's wash leaves no pixel near black, so a header that is mostly
// dark is one it has not dimmed.
fn undimmed_on(shot: &zakuro_core::Screen, slot: usize) -> bool {
    header_on(shot, slot).is_some_and(|(pixels, width, [x, y, w, h])| {
        let dark = pixels
            .chunks_exact(width * 4)
            .skip(y)
            .take(h)
            .flat_map(|row| row[4 * x..4 * (x + w)].chunks_exact(4))
            .filter(|px| px[..3].iter().all(|&c| c < 60))
            .count();
        dark * 4 > w * h
    })
}

// The one card the guest has left bright.
fn only_lit(shot: &zakuro_core::Screen, b: &Battle) -> Option<usize> {
    let mut lit = b
        .members
        .iter()
        .map(|(i, _)| *i)
        .filter(|&i| undimmed_on(shot, i));
    let one = lit.next()?;
    lit.next().is_none().then_some(one)
}

// Turn numbers only show on our turn. This is the member they belong to now.
fn ordered_actor(b: &Battle) -> Option<usize> {
    (b.order.iter().any(Option::is_some) && b.members.iter().any(|(i, _)| *i == b.actor))
        .then_some(b.actor)
}

// Average colour of a rectangle of RGBA pixels.
fn mean(pixels: &[u8], width: usize, [x, y, w, h]: [usize; 4]) -> [i32; 3] {
    let mut sum = [0u64; 3];
    let mut count = 0;
    for row in pixels.chunks_exact(width * 4).skip(y).take(h) {
        for px in row[4 * x..4 * (x + w)].chunks_exact(4) {
            for (s, c) in sum.iter_mut().zip(px) {
                *s += u64::from(*c);
            }
            count += 1;
        }
    }
    sum.map(|s| (s / count.max(1)) as i32)
}

// A hit jolts the portrait alone, along the diagonal. Anything else off its
// place is sliding in or out, and the cards have their own motion for that.
fn shaken(portraits: &[[f32; 2]]) -> [[i32; 2]; 4] {
    let mut shake = [[0; 2]; 4];
    for &[x, y] in portraits {
        for (slot, offset) in shake.iter_mut().enumerate() {
            let dx = (x - (79 * slot as i32 - 4) as f32).round() as i32;
            let dy = (y - 32.).round() as i32;
            if dx == dy && dx != 0 && dx.abs() <= 12 {
                *offset = [dx, dy];
            }
        }
    }
    shake
}

// How far up the summon circle goes, in canvas rows, and for how long after a
// place was last empty.
const SUMMON_RAISE: i32 = 50;
const SUMMON_TICKS: u64 = 120;

// Ticks a returned card waits for the guest to drop it, ticks it then takes to
// drop by itself, and ticks a new arrival is held back.
const DROP_WAIT: u64 = 8;
const DROP_TICKS: i32 = 14;
const ARRIVAL_WAIT: u64 = 10;

fn meter(value: u16, max: u16) -> i32 {
    69 * i32::from(value.min(max)) / i32::from(max.max(1))
}
impl Ui {
    fn card_art(
        &mut self,
        slot: usize,
        h: &Hero,
        order: Option<u16>,
        target: bool,
        subdued: bool,
        height: i32,
        full: i32,
        species: u16,
    ) {
        // The wash is a little darker while a command menu is up.
        let menu_shade = self.menu_shade;
        let width = self.card_pixels.width();
        let scale = width as i32 / 77;
        // Full-length cards keep every row of the guest's portrait.
        let rows = 128 + (full - H).max(0) * 41 / (FULL_H - H);
        if self.card_pixels.height() != (rows * scale) as u32 {
            self.card_pixels = Pixmap::new(width, (rows * scale) as u32).unwrap();
        }
        let p = &mut self.card_pixels;
        let bounds = |b: Box2| b.map(|v| v * scale);
        p.fill(tiny_skia::Color::BLACK);
        // How solid the grey behind the character is: more when bright.
        let see: u16 = if subdued && !h.knocked_out() {
            165
        } else {
            195
        };
        let header_end = (39 * scale) as usize * p.width() as usize;
        let art = &mut self.art;
        art.sprite(p, "partypanel", 2, 0, bounds([0, 39, 77, rows - 39]), 1.);
        // stbustup entry 1 sits at (-4,32) in slot zero. The panel itself
        // begins at (3,2). The header is drawn afterwards to cover the hair.
        /* brighten card bg */
        for px in p.data_mut().chunks_exact_mut(4) {
            for c in &mut px[..3] {
                *c += ((255 - *c) as u16 * 4 / 5) as u8;
            }
        }
        for px in p.data_mut()[header_end * 4..].chunks_exact_mut(4) {
            for c in &mut px[..3] {
                // Premultiplied, as the whole HUD is.
                *c = ((u16::from(*c) / 4 + 165) * see / 255) as u8;
            }
            px[3] = see as u8;
        }
        let [dx, dy] = self.shake[slot];
        art.battle_portrait(
            p,
            species,
            bounds([-7 + dx, 30 + dy, 91, 145]),
            h.tint(self.conditions.visible),
        );
        // Clear the header so no portrait pixels show through the gauges.
        let header = (39 * scale * p.width() as i32 * 4) as usize;
        for px in p.data_mut()[..header].chunks_exact_mut(4) {
            px.copy_from_slice(&[0, 0, 0, 255]);
        }
        art.sprite(p, "partypanel", 2, 0, bounds([0, 0, 77, 39]), 1.);
        art.sprite(p, "battlelow", 0, 1, bounds([0, 0, 77, 39]), 0.91);
        art.sprite(p, "battlelow", 0, 6, bounds([2, 14, 12, 7]), 1.);
        art.sprite(p, "battlelow", 0, 7, bounds([2, 27, 12, 7]), 1.);
        for (n, (value, max)) in [(h.hp, h.max_hp), (h.mp, h.max_mp)].into_iter().enumerate() {
            let y = n as i32 * 13;
            art.sprite(p, "battlelow", 0, 8, bounds([5, 22 + y, 69, 2]), 1.);
            let width = meter(value, max);
            if width > 0 {
                art.sprite(
                    p,
                    "battlelow",
                    0,
                    if n == 0 && crate::pages::low_hp(value, max) {
                        11
                    } else if n == 0 {
                        10
                    } else {
                        14
                    },
                    bounds([5, 22 + y, width, 2]),
                    1.,
                );
            }
        }
        let smirk = self.feedback.visible.smirks[slot];
        if smirk.word.alpha == 0. {
            // Its tag sits on the bottom edge, wherever that is cut.
            let [x, _, w, tall] = bounds([0, 0, 37, 11]);
            let bottom = (height * p.height() as i32 + full / 2) / full;
            art.sprite(
                p,
                "battlelow",
                0,
                5,
                [x, bottom - tall - scale, w, tall],
                1.,
            );
        }
        let light = if target { self.glow } else { [0; 3] };
        if h.knocked_out() || light != [0; 3] {
            for px in p.data_mut().chunks_exact_mut(4) {
                if h.knocked_out() {
                    let gray =
                        ((u16::from(px[0]) + 2 * u16::from(px[1]) + u16::from(px[2])) / 7) as u8;
                    px[..3].fill(gray);
                }
                let solid = px[3];
                for (c, v) in px[..3].iter_mut().zip(light) {
                    *c = c.saturating_add(v).min(solid);
                }
            }
        }
        if let Some(art) = &self.smirk {
            art.draw(p, slot, smirk);
        }
        if let Some(n) = order.filter(|_| h.hp != 0) {
            art.sprite(
                p,
                "battlelow",
                0,
                // Red until that turn has passed, as on the guest.
                if n >= self.turn_now { 17 } else { 18 },
                bounds([2, 40, 22, 12]),
                1.,
            );
            art.sprite(p, "battlelow", 0, 19 + n, bounds([8, 41, 10, 10]), 1.);
        }
        for (row, icon) in h
            .badges()
            .filter(|&icon| icon != 8 || self.smirk.is_none())
            .chain((smirk.badge && self.smirk.is_some()).then_some(8))
            .enumerate()
        {
            let badge = if matches!(icon, 0 | 1 | 5 | 8) {
                // Keep Sleep, Panic and KO opposite the turn number, clear of
                // the card's border, which is drawn over the face.
                bounds([59, 40, 16, 16])
            } else {
                bounds([3, 54 + 17 * row as i32, 16, 16])
            };
            art.sprite(p, "icon", 0, icon, badge, 1.);
        }
        // Wash the whole card out, turn number included, as strongly as
        // the guest does on the bottom screen.
        if subdued && !h.knocked_out() {
            // The guest washes the name and gauges darker than the face.
            let header = (39 * scale * p.width() as i32 * 4) as usize;
            for (n, px) in p.data_mut().chunks_exact_mut(4).enumerate() {
                let (keep, add) = if n * 4 < header {
                    (40, 7400)
                } else if menu_shade {
                    (43, 9200)
                } else {
                    (45, 10100)
                };
                let solid = u32::from(px[3]);
                for c in &mut px[..3] {
                    *c = ((u32::from(*c) * keep + add * solid / 255) / 100) as u8;
                }
            }
        }
    }

    // The frame only, or the card could not be seen through.
    fn card_frame(&mut self, [x, y, w, h]: Box2) {
        for edge in [
            [x - 2, y - 2, w + 4, 2],
            [x - 2, y + h, w + 4, 2],
            [x - 2, y, 2, h],
            [x + w, y, 2, h],
        ] {
            self.rect(edge, 0xc6c5c6, 225);
        }
    }

    fn card_panel(
        &mut self,
        slot: usize,
        area: Box2,
        h: &Hero,
        order: Option<u16>,
        target: bool,
        subdued: bool,
        full: i32,
    ) {
        let [x, y, w, height] = area;
        let ink = if subdued { 0xadadad } else { 0xffffff };
        let species = self.faces.show(slot, h.species, self.drop[slot], self.tick);
        // The old card leaves with its own name and figures, not the next one's.
        let worn = if species == h.species {
            self.worn[slot] = Some((h.clone(), order));
            None
        } else {
            self.worn[slot].clone()
        };
        let (h, order) = worn.as_ref().map_or((h, order), |(h, order)| (h, *order));
        // Drawing a card is slow, and effects repaint the row every frame
        // without changing what's on it.
        let key = format!(
            "{:?}",
            (
                (h, species, order, target, subdued, height, full),
                (self.shake[slot], self.turn_now, self.menu_shade),
                target.then_some(self.glow),
                self.feedback.visible.smirks[slot],
                h.tint(self.conditions.visible),
                self.card_pixels.width(),
            )
        );
        match &self.card_cache[slot] {
            Some((kept, picture)) if *kept == key => self.card_pixels.clone_from(picture),
            _ => {
                self.card_art(slot, h, order, target, subdued, height, full, species);
                self.card_cache[slot] = Some((key, self.card_pixels.clone()));
            }
        }
        self.card_frame(area);
        crate::iv_art::blit_top(&mut self.canvas, &self.card_pixels, area, full);
        // Our own art is sharper than the canvas too, with HD textures.
        let (pw, ph) = (self.card_pixels.width(), self.card_pixels.height());
        self.sharp.push(Patch {
            dest: area,
            painted: read_rect(self.canvas.data(), area),
            source: Source {
                pixels: self.card_pixels.data().to_vec().into(),
                width: pw,
                height: ph,
                origin: [x as f32, y as f32],
                unit: [w as f32 / pw as f32, full as f32 / ph as f32],
            },
        });
        self.iv_name([x + 3, y, w - 6, 16], ink, &h.name, 0.5);
        for (row, v) in [h.hp, h.mp].into_iter().enumerate() {
            self.iv_number(
                [x + 65, y + 16 + row as i32 * 19, 42, 17],
                if row == 0 && crate::pages::low_hp(v, h.max_hp) {
                    0xff3931
                } else {
                    ink
                },
                &v.to_string(),
                1.,
            );
        }
        if self.feedback.visible.smirks[slot].word.alpha == 0. {
            self.iv_number(
                // Sized and placed as the guest draws it, or it jumps as
                // our card takes over from the copy and back.
                [x + 16, y + height - 17, 26, 18],
                // Faded with the face, as on the guest.
                if subdued { 0xc0c0c0 } else { 0xffffff },
                &h.level.to_string(),
                1.,
            );
        }
        let header = mean(
            self.canvas.data(),
            1280,
            [x + 4, y + 4, 1, 1].map(|v| v as usize),
        );
        self.grey_head[slot] = header.iter().any(|&c| c >= 50);
        self.tags[slot] = (self.feedback.visible.smirks[slot].word.alpha == 0.)
            .then(|| (read_rect(self.canvas.data(), tag_area(area)), subdued));
    }

    fn fading_cards(&mut self, formation: Formation) {
        for i in 1..4 {
            let alpha = self.departing.alpha[i];
            if alpha == 0 {
                continue;
            }
            let Some(h) = self.departing.last[i].take() else {
                continue;
            };
            let area = formation.bounds(i, 0);
            // Cross to the empty place under it, so the frame never leaves and
            // EMPTY does not snap in once the card has gone.
            let [x, y, w, height] = area;
            let outer = [x - 2, y - 2, w + 4, height + 4];
            let under = read_rect(self.canvas.data(), outer);
            write_rect(self.canvas.data_mut(), outer, &vec![0; under.len()]);
            self.card_panel(i, area, &h, None, false, false, formation.height);
            self.departing.last[i] = Some(h);
            let mut mixed = read_rect(self.canvas.data(), outer);
            let alpha = u16::from(alpha);
            for (card, &empty) in mixed.iter_mut().zip(&under) {
                let sum = u16::from(*card) * alpha + u16::from(empty) * (255 - alpha);
                *card = ((sum + 127) / 255) as u8;
            }
            write_rect(self.canvas.data_mut(), outer, &mixed);
        }
    }

    // The game can go on naming whoever acted last with another member's menu
    // up, even from the fight before. The guest's cards show whose it is.
    fn check_actor(&mut self, b: &Battle) -> usize {
        if b.mode == 30
            || self
                .actor_fix
                .is_some_and(|(said, order, _)| said != b.actor || order != b.order)
        {
            self.actor_fix = None;
        }
        if b.command_actor().is_some() {
            let shown = if self.skills_on_portraits && !self.full_length_cards {
                self.impacts.surface.as_ref().and_then(|s| only_lit(s, b))
            } else {
                self.impacts.peek
            };
            if let Some(shown) = shown {
                self.turn_fresh = false;
                self.actor_fix = (shown != b.actor).then_some((b.actor, b.order, shown));
            }
        }
        self.actor_fix.map_or(b.actor, |(.., shown)| shown)
    }

    pub(super) fn battle_cards(&mut self, b: &Battle, formation: Formation) {
        // Turn numbers appearing means a new turn of ours. Before the check
        // below, so that the guest's own cards can still overrule it.
        let numbered = b.order.iter().any(Option::is_some);
        // They also come back after a swap or summon, partway through a turn.
        let lineup = std::array::from_fn(|slot| {
            b.members
                .iter()
                .find(|(i, _)| *i == slot)
                .map(|(_, h)| h.species)
        });
        if std::mem::replace(&mut self.lineup, lineup) != lineup {
            self.swapped = true;
        }
        if b.mode == 30 {
            self.swapped = false;
        }
        if b.mode == 30 || (numbered && !self.had_order && !self.swapped) {
            self.turn_fresh = true;
        }
        if numbered && self.had_order && b.command_actor().is_some() {
            self.swapped = false;
        }
        self.had_order = numbered;
        let actor = self.check_actor(b);
        let corrected;
        let b = if actor == b.actor {
            b
        } else {
            corrected = Battle { actor, ..b.clone() };
            &corrected
        };
        // The menu reports itself closed for a tick or two as it changes. Draw
        // it as still open while we hold its picture, or kept faces flash in.
        let gap = b.command_actor().is_none()
            && self.impacts.hold > 0
            && self.impacts.surface.is_some()
            && self.impacts.commander == Some(b.actor);
        let focus = b.command_actor().or(gap.then_some(b.actor));
        let formation = formation.cut_short(self.card_cut());
        // The command menu closes before the attack plays. Turn numbers only
        // show on our turn, so keep the others greyed while they are up.
        // As a turn of ours starts, the guest still names whoever acted last,
        // or Flynn as a fight opens, for a moment even with a full menu up.
        // Until the leader's own menu shows, light the leader.
        let leader = b
            .members
            .iter()
            .find(|(i, _)| b.order[*i] == Some(0))
            .map(|(i, _)| *i);
        // Whoever is first in the turn order always moves first. Before the
        // numbers load there is no leader, and nothing to settle.
        // Otherwise the guest's cards settle it, once a menu is up.
        // Only once it has stayed on: the flag can flicker as a turn starts.
        self.auto_run = if b.auto {
            self.auto_run.saturating_add(1)
        } else {
            0
        };
        if self.auto_run > 60 {
            self.turn_fresh = false;
        }
        // The enemy phase can still be reported once our numbers are up.
        // A group target lights every header. The active command already
        // names the caster, even if this is the first frame we rendered.
        let first = leader.filter(|_| self.turn_fresh && !b.auto && b.target.is_none());
        let acting = first.or(focus).or_else(|| ordered_actor(b));
        self.menu_shade = focus.is_some();
        let current = first.unwrap_or(b.actor);
        self.turn_now = b.order.get(current).copied().flatten().unwrap_or(0);
        let mut frame = None;
        // Stay undimmed from picking an ally until the next menu, or our cards
        // turn grey for a moment before the guest's copy of the cast arrives.
        if b.target.is_some() {
            self.impacts.cast = Some(b.actor);
        } else if b.mode == 30 || focus.is_some() || self.impacts.cast != Some(b.actor) {
            self.impacts.cast = None;
        }
        // The guest's skill list runs across the cards as one piece. Keep them
        // level and close the gaps between them while it can be up.
        // Only while a skill or item list is open, not at the commands above
        // it. A list can read as closed for a moment as it changes rows.
        let listing = matches!(b.mode, 8 | 10);
        if !listing && !gap {
            self.impacts.list.clear();
        } else if listing && !b.list.is_empty() {
            self.impacts.list.clone_from(&b.list);
        }
        let menu = self.skills_on_portraits && focus.is_some() && !self.impacts.list.is_empty();
        // As on the guest, a place with nobody in it stays on show.
        for slot in (0..4).filter(|&slot| b.members.iter().all(|(i, _)| *i != slot)) {
            self.vacated[slot] = Some(self.tick);
            self.emptied[slot] = true;
            let [x, y, w, h] = formation.bounds(slot, 0);
            self.art
                .sprite(&mut self.canvas, "partypanel", 2, 0, [x, y, w, h], 0.55);
            self.card_frame([x, y, w, h]);
            let listed = focus.is_some_and(|actor| {
                let start = if actor < 2 { actor + 1 } else { actor - 2 };
                menu && (start..start + 2).contains(&slot)
            });
            if self.returning_card(slot, formation) {
                continue;
            }
            self.faces.clear(slot);
            self.drops.clear(slot);
            self.drop[slot] = 0;
            if listed {
                continue;
            }
            self.art.sprite(
                &mut self.canvas,
                "battlelow",
                0,
                27,
                [x + 7, y + h / 2 - 15, 96, 30],
                1.,
            );
        }
        self.fading_cards(formation);
        // A demon summoned to an empty place is in the party a few ticks before
        // the guest moves its card out of sight, ready to arrive.
        for (i, _) in &b.members {
            let i = *i;
            self.leaving[i] = None;
            if std::mem::take(&mut self.emptied[i]) {
                self.unseen_until[i] = self.tick + ARRIVAL_WAIT;
            }
            if self.tick < self.unseen_until[i] {
                self.drop[i] = super::swap::DEPTH;
            }
        }
        for (i, h) in &b.members {
            let i = *i;
            let actor = focus == Some(i);
            let lit = first.map_or(actor, |first| first == i);
            let target = b.target.is_some_and(|t| t.marked(i));
            // Cards stay level, as on the guest: borders, level tags and effects
            // all go by the card's resting place.
            let area = formation.bounds(i, 0);
            // The guest keeps the outline on whoever is acting after their
            // menu closes.
            let attacking = focus.is_none()
                && b.mode != 30
                && acting == Some(i)
                && !(b.mode == 31 && b.partner_acting());
            if lit || attacking {
                frame = Some(area);
            }
            // While the guest's copy shows our turn, its dimming wins, or a
            // heal would leave our headers grey above bright faces.
            let copied = b.mode != 30 && focus.is_none() && self.guest_undimmed(i);
            let subdued = !copied
                && self.impacts.cast.is_none()
                && ((acting.is_some_and(|a| a != i) && b.target.is_none())
                    || (b.mode == 31 && b.partner_acting()));
            self.card_panel(i, area, h, b.order[i], target, subdued, formation.height);
            match b.target {
                Some(crate::battle::AllyTarget::Single(_)) => {
                    self.hits.push((area, Intent::Ally(i)))
                }
                Some(crate::battle::AllyTarget::Group(_))
                    if target && b.keys.iter().any(|k| k.0 == Pad::A) =>
                {
                    self.hits.push((area, Intent::Key(Pad::A)))
                }
                _ => {}
            }
            // With the list up, the whole row is painted as one strip below.
            if menu {
                continue;
            }
            // Heals, buffs and damage light up the whole guest card. Only our
            // header is tinted to match: faces keep one picture throughout.
            if focus.is_none() && self.drop[i] == 0 {
                self.impact_header(i, area);
            }
        }
        let cards = std::array::from_fn(|i| formation.bounds(i, 0));
        for (i, _) in &b.members {
            if self.drop[*i] > 0 {
                self.vacated[*i] = Some(self.tick);
            }
        }
        // Swapped cards move first.
        self.drop_cards(b, formation);
        for (i, _) in &b.members {
            let i = *i;
            let [x, y, w, _] = formation.bounds(i, 0);
            let anchor = x + (w - 128) / 2;
            let split = self.feedback.visible.labels[i + 4].is_some()
                || self.feedback.visible.damage[i + 4].amount != 0;
            // Ours only stands in until the guest's figures can be copied.
            if menu || self.guest_numbers {
                continue;
            }
            for slot in [i, i + 4] {
                let label = self.feedback.visible.labels[slot];
                let damage = self.feedback.visible.damage[slot];
                if label.is_none() && damage.amount == 0 {
                    continue;
                }
                let (left, top, width, height, center) = if !split {
                    (anchor + 1, y + 96, 126, 58, y + 78)
                } else {
                    let upper = (slot == i) != self.feedback.visible.damage[i + 4].above;
                    let top = y + if upper { 54 } else { 109 };
                    (x + 23, top + 21, 82, 35, top + 10)
                };
                if let Some(label) = label {
                    let width = if split { 66 } else { w };
                    label.draw(
                        &self.art,
                        &mut self.canvas,
                        x + (w - width) / 2 + if split { 9 } else { 0 },
                        center,
                        width,
                    );
                }
                let area = [left, top, width, height];
                if damage.amount != 0
                    && !damage.draw(&self.art, &mut self.canvas, &mut self.number, area)
                {
                    self.text(
                        area,
                        if damage.amount < 0 { 0xff8866 } else { LIME },
                        41.,
                        &format!("{:+}", damage.amount),
                    );
                }
            }
        }
        // Ringed once every face is in, and before the list opens over them.
        for (i, _) in &b.members {
            // A moving card was finished before it moved.
            if self.drop[*i] == 0 {
                self.finish_card(*i, formation.bounds(*i, 0));
            }
        }
        // The list is drawn by us, see-through, so the art under it stays ours.
        let entries = if menu {
            self.impacts.list.clone()
        } else {
            Vec::new()
        };
        let rows = entries.len().min(6);
        // The first two members' lists open to the right, over the next two
        // cards; the others open to the left.
        let start = if b.actor < 2 {
            b.actor + 1
        } else {
            b.actor.saturating_sub(2)
        };
        let selected = b.selected.min(rows.saturating_sub(1));
        // Fit six rows plus the selected row's overhang above the footer.
        let step = if rows == 6 {
            (H - 56 - 1) / 6
        } else {
            LIST_ROW
        };
        let clickable = listing && !b.commands.is_empty() && !b.list.is_empty();
        let row = |index: usize| {
            let [x, y, ..] = formation.bounds(start, 0);
            let right = formation.bounds(start + 1, 0)[0] + W;
            [x - 3, y + 56 + index as i32 * step, right - x + 6, step]
        };
        // A new list, or the same one moved to another card, fades in afresh.
        let shown = (rows > 0).then(|| (b.actor, entries.clone()));
        if shown != self.list_shown {
            self.list_shown = shown;
            self.list_since = self.tick;
        }
        let age = self.tick.saturating_sub(self.list_since) as i64 - LIST_HOLD;
        let chosen_in = age >= rows as i64 * ROW_LAG + 4;
        for (i, entry) in entries.iter().take(rows).enumerate() {
            let fade = (age + 1 - i as i64 * ROW_LAG).clamp(0, ROW_FADE);
            if fade == 0 || i == selected && chosen_in {
                continue;
            }
            if clickable {
                self.hits.push((row(i), Intent::Move(b.first + i)));
            }
            let [x, y, w, h] = row(i);
            let faded = |full: i64| (full * fade / ROW_FADE) as u16;
            // Washed by itself first, which leaves the art under it sharp.
            self.veil(row(i), 0xf4, faded(170));
            let bare = read_rect(self.canvas.data(), row(i));
            self.rect([x, y + h - 1, w, 1], 0x505050, 255);
            self.list_row(entry, row(i), false, b.dimmed & (1 << i) != 0);
            if fade < ROW_FADE {
                let mut lettered = read_rect(self.canvas.data(), row(i));
                for (to, &from) in lettered.iter_mut().zip(&bare) {
                    let mix = i64::from(from) * (ROW_FADE - fade) + i64::from(*to) * fade;
                    *to = (mix / ROW_FADE) as u8;
                }
                write_rect(self.canvas.data_mut(), row(i), &lettered);
            }
        }
        // Keep the cut-in inside the existing portrait band. Leave all
        // four vitals, the battlefield and the partner's own HP visible.
        if let (Some(partner), Some(left)) =
            (&b.partner, b.partner_x.filter(|_| b.partner_acting()))
        {
            let key = self.art.guest_key(partner.id);
            if let Some(pic) = self.art.layer("stbustup", key, 1) {
                let area = formation.partner_bounds(left, pic.width(), pic.height());
                self.rect(area, 0xffffff, 255);
                self.art
                    .sprite(&mut self.canvas, "stbustup", key, 1, area, 1.);
                // The sliding face can sit under a different member's name.
                let [x, y, w, h] = area;
                self.rect([x, y + h - 22, w, 22], 0, 216);
                self.iv_name([x + 2, y + h - 21, w - 4, 19], LIME, &partner.name, 0.5);
                frame = Some(area);
            }
        }
        self.crt.cards = (0..4).map(|slot| formation.bounds(slot, 0)).collect();
        // No outline round a place its card has yet to slide into.
        let frame = frame.filter(|area| {
            !cards
                .iter()
                .position(|c| c[0] == area[0])
                .is_some_and(|slot| self.entrance.arriving(slot))
        });
        // Draw after the neighbouring cards so their edges never clip the glow.
        self.outlined = frame.is_some();
        if let Some([x, y, w, h]) = frame {
            let alpha = f32::from(self.pulse) / f32::from(PULSE_PEAK);
            for (index, r) in [
                (75, [x - 9, y - 9, w + 18, 23]),
                (74, [x - 9, y + h - 14, w + 18, 23]),
                (76, [x - 9, y + 14, 10, h - 28]),
                (77, [x + w - 1, y + 14, 10, h - 28]),
            ] {
                self.art
                    .sprite(&mut self.canvas, "battlelow", 0, index, r, alpha);
            }
        }
        // The guest's effects go over every card and border, in its own order.
        self.effect_sprites(cards);
        self.smirk_splashes(b, formation);
        if !menu {
            self.number_sprites(cards[0]);
        }
        // The chosen row stands out, reaching over the lit card and its outline.
        if let Some(entry) = entries.get(selected).filter(|_| chosen_in) {
            let [x, y, w, h] = row(selected);
            let x = if b.actor < 2 { x - 7 } else { x };
            let area = [x, y - 1, w + 7, h + 2];
            if clickable {
                self.hits.push((area, Intent::Move(b.first + selected)));
            }
            self.rect(area, 0, 255);
            self.rect([x, y + h - 2, w + 7, 3], 0xc3080a, 255);
            self.list_row(entry, area, true, b.dimmed & (1 << selected) != 0);
        }
    }

    // Washes `area` toward `value`, in the HUD and in the sharp faces under it,
    // so that the art showing through stays as sharp as beside it.
    fn veil(&mut self, area: Box2, value: u8, alpha: u16) {
        let [left, top, w, h] = area;
        // White laid over premultiplied pixels, opacity included.
        let wash = |pixel: &mut [u8]| {
            for (n, c) in pixel.iter_mut().enumerate() {
                let toward = if n == 3 { 255 } else { u16::from(value) };
                *c = ((u16::from(*c) * (255 - alpha) + toward * alpha) / 255) as u8;
            }
        };
        let canvas = self.canvas.data_mut();
        for patch in &mut self.sharp {
            let [px, py, pw, ph] = patch.dest;
            // Pixels still showing this face before the wash still do after.
            for y in top.max(py)..(top + h).min(py + ph) {
                for x in left.max(px)..(left + w).min(px + pw) {
                    let now = 4 * (y * 1280 + x) as usize;
                    let then = 4 * ((y - py) * pw + x - px) as usize;
                    if canvas[now..now + 4] == patch.painted[then..then + 4] {
                        wash(&mut patch.painted[then..then + 4]);
                    }
                }
            }
            let source = &mut patch.source;
            let [width, height] = [source.width, source.height].map(|v| v as usize);
            // The source pixels whose centres fall under the wash.
            let span = |from: i32, len: i32, origin: f32, unit: f32, size: usize| {
                let at = |v: i32| ((v as f32 - origin) / unit - 0.5).ceil().max(0.) as usize;
                at(from).min(size)..at(from + len).min(size)
            };
            let across = span(left, w, source.origin[0], source.unit[0], width);
            let down = span(top, h, source.origin[1], source.unit[1], height);
            if across.is_empty() || down.is_empty() {
                continue;
            }
            let pixels = std::sync::Arc::make_mut(&mut source.pixels);
            for y in down {
                let line = 4 * width * y;
                for pixel in
                    pixels[line + 4 * across.start..line + 4 * across.end].chunks_exact_mut(4)
                {
                    wash(pixel);
                }
            }
        }
        for y in top.max(0)..(top + h).min(720) {
            for x in left.max(0)..(left + w).min(1280) {
                let at = 4 * (y * 1280 + x) as usize;
                wash(&mut canvas[at..at + 4]);
            }
        }
    }

    // One skill or item: its icon, name and cost.
    fn list_row(&mut self, entry: &crate::battle::Entry, area: Box2, on: bool, dim: bool) {
        let [x, y, w, h] = area;
        let ink = match (dim, on) {
            (true, _) => 0x7a7a7c,
            (false, true) => 0xffffff,
            (false, false) => 0,
        };
        let mid = y + h / 2;
        if let Some(icon) = entry.icon {
            self.art.sprite(
                &mut self.canvas,
                "icon",
                1,
                icon,
                [x + 9, mid - 9, 18, 18],
                1.,
            );
        }
        let cost = entry.detail.strip_suffix(" MP");
        let kept = if cost.is_some() || !entry.detail.is_empty() {
            66
        } else {
            8
        };
        self.iv_text([x + 30, mid - 10, w - 30 - kept, 20], ink, &entry.name, 0.);
        let right = x + w - 14;
        if let Some(cost) = cost {
            self.rect([right - 45, mid - 8, 45, 16], 0, 255);
            self.iv_number([right - 43, mid - 8, 26, 16], 0xffffff, cost, 1.);
            self.iv_name([right - 15, mid - 4, 15, 11], 0x6cc031, "MP", 0.);
        } else if !entry.detail.is_empty() {
            // The letter: the sign has only a coarse strike.
            let detail = entry.detail.replace('×', "x");
            self.iv_name([right - 45, mid - 9, 45, 18], ink, &detail, 1.);
        }
    }

    // Puts our level tag back over whatever face was copied or kept, so it is
    // always the same one, then rings the card.
    fn finish_card(&mut self, slot: usize, area: Box2) {
        let dimmed = self.grey_head[slot];
        // A hit or a cast lights the whole card, tag included.
        let lit_up = self.impacts.cast.is_some()
            || [slot, slot + 4].into_iter().any(|n| {
                self.feedback.visible.labels[n].is_some()
                    || self.feedback.visible.damage[n].amount != 0
            });
        if let Some((tag, washed)) = self.tags[slot].as_ref().filter(|_| !lit_up) {
            let mut tag = tag.clone();
            if dimmed && !washed {
                for px in tag.chunks_exact_mut(4) {
                    for c in &mut px[..3] {
                        *c = ((u32::from(*c) * 43 + 9200) / 100) as u8;
                    }
                }
            }
            write_rect(self.canvas.data_mut(), tag_area(area), &tag);
        }
        self.ring_card(area, dimmed);
    }

    // The thin dark line the guest draws round each card. A dimmed card's is
    // washed to grey, which its header tells: a lit one is black.
    // Takes the header as first drawn: a hit tints it afterwards, and reading it
    // then would turn the dark inner line grey for as long as the flash.
    fn ring_card(&mut self, [x, y, w, h]: Box2, grey: bool) {
        let line = if grey { 0x606060 } else { 0x101010 };
        for edge in [
            [x, y, w, 2],
            [x, y + h - 2, w, 2],
            [x, y + 2, 2, h - 4],
            [x + w - 2, y + 2, 2, h - 4],
        ] {
            self.rect(edge, line, 255);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn traditional_list_hits_stop_above_the_hint_on_either_side() {
        let formation = Formation::new(708, true).full_length(true);
        assert_eq!(formation.list_hint(), None);
        let short = formation.cut_short(FULL_H - H);
        let [left, y, width, height] = short.list_hint().unwrap();
        assert_eq!(left + width, short.bounds(3, 0)[0] + W + 2);
        assert_eq!(y + height, 708);
        for (actor, mode) in [(0, 8), (3, 10)] {
            let mut ui = Ui::new(None, 16. / 9.).unwrap();
            ui.battle_ui(false);
            ui.card_grow = 0;
            let mut b = Battle {
                actor,
                mode,
                first: 2,
                selected: 5,
                total: 8,
                commands: vec!["Select".into()],
                list: vec![
                    crate::battle::Entry {
                        rank: 0,
                        id: None,
                        icon: None,
                        name: "Bufu".into(),
                        detail: "5 MP".into(),
                    };
                    6
                ],
                ..Default::default()
            };
            ui.battle_cards(&b, formation);
            assert!(ui.hits.is_empty());
            ui.tick += LIST_SETTLED;
            ui.battle_cards(&b, formation);
            let hit = |row: i32| ui.hit((200. / 1280., row as f32 / 720.), false);
            assert_eq!(hit(523), Some(Intent::Move(2)));
            assert_eq!(hit(y - 5), Some(Intent::Move(7)));
            assert_eq!(hit(y), None);
            assert_eq!(ui.hit((950. / 1280., 620. / 720.), false), None);
            b.list.clear();
            ui.hits.clear();
            ui.battle_cards(&b, formation);
            assert!(ui.hits.is_empty());
        }
    }

    #[test]
    fn group_healing_has_no_movable_cursor_or_hit_on_an_unmarked_card() {
        use crate::battle::AllyTarget;
        let mut ui = Ui::new(None, 1.6).unwrap();
        let h = Hero {
            species: 0,
            smirk: false,
            ailments: 0,
            unit: 0,
            name: "Flynn".into(),
            hp: 65,
            max_hp: 138,
            mp: 25,
            max_mp: 80,
            level: 11,
        };
        let mut battle = Battle {
            members: (0..4).map(|slot| (slot, h.clone())).collect(),
            mode: 35,
            target: Some(AllyTarget::Group([1, 1, 0, 1])),
            keys: vec![Action(Pad::A, "OK")],
            ..Default::default()
        };
        let formation = Formation::new(708, true);
        let mut hits = |b: &Battle| {
            ui.hits.clear();
            ui.battle_cards(b, formation);
            std::array::from_fn(|i| {
                let [x, y, _, _] = formation.bounds(i, 0);
                ui.hit(((x + 50) as f32 / 1280., (y + 90) as f32 / 720.), false)
            })
        };
        let ok = Some(Intent::Key(Pad::A));
        assert_eq!(hits(&battle), [ok, ok, None, ok]);
        battle.keys.clear();
        assert_eq!(hits(&battle), [None; 4]);
        battle.mode = 34;
        battle.target = Some(AllyTarget::Single(1));
        assert_eq!(hits(&battle), [0, 1, 2, 3].map(|i| Some(Intent::Ally(i))));
    }
    #[test]
    fn knockout_fades_visually_and_never_owns_input_or_replaces_a_new_ally() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut hero = Hero {
            species: 426,
            smirk: false,
            ailments: 0x40,
            unit: 4,
            name: "Melchom".into(),
            hp: 0,
            max_hp: 91,
            mp: 52,
            max_mp: 92,
            level: 10,
        };
        let mut b = Battle {
            members: vec![(3, hero.clone())],
            ..Battle::default()
        };
        ui.departing.advance(&b, 0, |_| None);
        b.members.clear();
        b.target = Some(crate::battle::AllyTarget::Single(0));
        for t in 1..=5 {
            ui.departing.advance(&b, t, |_| Some(170));
        }
        assert_eq!(ui.departing.alpha[3], 170);
        let layout = Formation::new(708, true);
        ui.battle_cards(&b, layout);
        assert!(ui.hits.is_empty());
        let [x, y, _, _] = layout.bounds(3, 0);
        // The fading card, over whatever the empty place under it shows.
        let alpha = ui.canvas.pixel(x as u32 + 4, y as u32 + 5).unwrap().alpha();
        assert!((170..255).contains(&alpha));
        hero.hp = 50;
        hero.unit = 2;
        b.members.push((3, hero));
        assert!(ui.departing.advance(&b, 6, |_| Some(120)));
        assert_eq!(ui.departing.alpha, [0; 4]);
        assert!(ui.departing.last[3].is_none());
    }
    #[test]
    fn vitals_stay_inside_native_cutout() {
        assert_eq!(
            [meter(103, 103), meter(51, 102), meter(0, 0), meter(100, 1)],
            [69, 34, 0, 69]
        );
    }
    #[test]
    fn partner_crosses_only_the_portrait_band() {
        for bottom in [560, 708] {
            let group = Formation::new(bottom, true);
            for left in [296, 266, 241, 201, 120, 40] {
                let [x, y, w, h] = group.partner_bounds(left, 91, 145);
                assert!(x >= group.bounds(0, 0)[0] && x + w <= group.bounds(3, 0)[0] + W);
                assert_eq!(y, group.bounds(0, 0)[1] + 55);
                assert_eq!(y + h, group.base);
                assert!((145 * w - 91 * h).abs() <= 72);
            }
        }
    }

    #[test]
    fn a_low_left_aim_line_clears_even_the_raised_last_slot() {
        // Project a low target and the bend in its leader on the top screen.
        for aspect in [1.6, 5. / 3., 16. / 9., 21. / 9.] {
            let (width, height) = extent(aspect);
            let [x, y, w, _] = Formation::new(708, true).bounds(3, 8);
            let right = (width as i32 - 1280) / 2 + x + w + 9;
            let top = height as i32 - 720 + y - 9;
            // The top projection preserves the vertical scale of both axes.
            let marker = width as i32 / 2 - (200 - 126) * height as i32 / 240;
            let line_y = height as i32 * 147 / 240 + (right - marker).max(0) * 56 / 54;
            assert!(top > line_y);
        }
    }

    #[test]
    fn handoff_and_selection_keep_distinct_slots() {
        for partner in [false, true] {
            let formation = Formation::new(708, partner);
            for i in 0..4 {
                let [x, y, w, h] = formation.bounds(i, 0);
                assert!(x + w < formation.bounds(i + 1, 8)[0]);
                assert_eq!(y + h, 708);
                assert_eq!(formation.bounds(i, 8)[1], y - 8);
                assert!(y >= 486);
            }
            assert_eq!(formation.partner_y, partner.then_some(477));
        }
    }
}

#[cfg(test)]
mod shake_tests {
    #[test]
    fn a_jolt_moves_its_card_and_a_slide_does_not() {
        // Slot one mid-hit, slot three mid-slide, slot zero at rest.
        let shake = super::shaken(&[[83., 40.], [253., 32.], [-4., 32.]]);
        assert_eq!(shake, [[0, 0], [8, 8], [0, 0], [0, 0]]);
    }
}
