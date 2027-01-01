pub(crate) const MENU_FONT: &[u8] = include_bytes!("../engine/vendor/menu-font.ttf");
const LATIN_FONT: &[u8] = include_bytes!("../assets/NotoSans-SemiBold.ttf");
mod allot;
mod apps;
pub(crate) mod bars;
mod book;
pub(crate) mod camp;
mod cards;
mod care;
mod change;
mod choice;
pub(crate) use choice::{observe_dialogue, set_page, upper_screen};
pub(crate) use scene::scales_speech;
mod combat;
pub(crate) use combat::observe_battle;
mod destinations;
mod entrance;
mod entry;
mod fill;
mod gear;
mod growth;
mod halo;
pub(crate) use growth::Farewell;
mod hints;
mod ink;
mod lower;
mod mido;
mod navigator;
mod popup;
pub(crate) use navigator::observe_field;
pub(crate) use partner::jolt;
mod panel;
mod paper;
mod partner;
mod pause;
mod play_log;
mod prologue;
mod rail;
mod reserve;
mod roster;
mod scene;
mod scenery;
pub(crate) use fade::{Kind, Sheet};
pub(crate) use glass::{BAND, BAND_PICTURE};
use hints::Slots;
pub(crate) use scene::{growth_sheet, lesson_sheet, sheet, Region};
pub(crate) use toll::{talking, Toll};
mod crt;
mod deck;
mod difficulty;
mod fade;
mod fusion;
mod glass;

mod heirs;
mod shop;
mod skills;
mod sprites;
mod status;
mod strip;
mod surface;
mod tabs;
mod whisper;
pub(crate) use surface::{place, Canvas, Surface};
mod swap;
mod title;
mod toll;
mod topics;
use crate::{
    controls::Intent,
    game::{Action, View},
    Result,
};
use ab_glyph::{point, Font, FontArc, ScaleFont};
use tiny_skia::{FilterQuality, Paint, Pixmap, PixmapPaint, PixmapRef, Rect, Transform};
use zakuro_core::services::hid::PadState as Pad;
const INK: u32 = 0x0a1014;
const LIME: u32 = 0xc6ff67;
const GOLD: u32 = 0xffda83;
const PAPER: u32 = 0xf8f7ee;
type Box2 = [i32; 4];
pub struct Ui {
    viewport: [i32; 2],
    canvas: surface::Canvas,
    // Window pixels to a step of the layout grid.
    density: f32,
    panel: camp::Panel,
    previews: std::collections::HashMap<u16, Option<Pixmap>>,
    font: FontArc,
    cjk: FontArc,
    custom_font: Option<FontArc>,
    show_alignment: bool,
    pub neutral_limit: u8,
    skills_on_portraits: bool,
    // Keep those cards long while a command menu is up.
    full_length_cards: bool,
    // How far short cards have grown back, and when that was last stepped.
    card_grow: u8,
    card_tick: u64,
    card_hold: u8,
    // Where the battle has been over the last few ticks: see `cards::LAG`.
    phases: std::collections::VecDeque<(u64, cards::Phase)>,
    // What to add to the tick to be in step with the guest's own pulse, and
    // the brightness that was last read from it.
    clock: u64,
    clock_light: f32,
    sprites: std::sync::Arc<Vec<zakuro_gpu::Sprite>>,
    // How far the guest has each card's portrait off its place.
    shake: [[i32; 2]; 4],
    // And how far down its place, as a demon is swapped.
    drop: [i32; 4],
    faces: swap::Faces,
    // When each place was last empty, or its card on the way out.
    vacated: [Option<u64>; 4],
    // When a returned demon's card started to leave, which places were last
    // drawn empty, and until when a new arrival stays out of sight.
    leaving: [Option<u64>; 4],
    emptied: [bool; 4],
    unseen_until: [u64; 4],
    // Who was last drawn in each place, and whether that has changed since the
    // last command menu.
    lineup: [Option<u16>; 4],
    swapped: bool,
    // What each card last showed of its own member, and that one's turn.
    worn: [Option<(crate::pages::Hero, Option<u16>)>; 4],
    drops: swap::Drops,
    // Set once the guest's damage figures have been seen in this fight.
    guest_numbers: bool,
    // The turn number of whoever is acting. Lower ones have had their go.
    turn_now: u16,
    // Nobody has had their menu yet this turn.
    turn_fresh: bool,
    had_order: bool,
    auto_run: u8,
    // A wrong actor from the game: what it says, the turn numbers then, and
    // who the guest's cards show instead.
    actor_fix: Option<(usize, [Option<u16>; 4], usize)>,
    menu_shade: bool,
    pub undub: bool,
    subtitles: prologue::Subtitles,
    translate: bool,
    extended_text: bool,
    strings: Option<crate::i18n::Catalog>,
    art: crate::iv_art::Atlas,
    iv_font: ink::Fonts,
    motion: crate::motion::Motion,
    actor_motion: crate::motion::Motion,
    reveal: shop::Reveal,
    rail: rail::Rail,
    deck: deck::Deck,
    scanned: mido::Scanned,
    closing_list: mido::ClosingList,
    panel_turn: panel::Panel,
    /// The way between large and small cards in Camp.
    zoom: camp::Zoom,
    dismissal: status::Dismissal,
    list_motion: crate::motion::Motion,
    target_light: [u8; 3],
    app_flash: crate::motion::Flash<4>,
    history_flash: crate::motion::Flash<3>,
    entrance: entrance::Entrance,
    /// How far away the cards are that come for a hit in a talk.
    pub toll: Option<u16>,
    popups: popup::Popups,
    fade: fade::Fade,
    /// The picture before is to stay, as the game has begun to close the page.
    pub kept: bool,
    /// Whether the page on show is leaving, and the one after it not there yet.
    pub parting: Option<crate::camp::Parting>,
    /// How far to the right the page is, of its width, when it slides over the
    /// scene and does not come in by squares.
    pub glide: Option<f32>,
    /// Whether the page on show has only begun to come in.
    pub arriving: bool,
    // The row of a menu that is on its way out.
    still: Option<usize>,
    // Show Back and OK beside the other keys, as the lower screen does.
    all_keys: bool,
    /// The framed keys have a plate of their own.
    plated: bool,
    // They are on the black band of a page, and lower.
    banded: bool,
    /// Ticks since such keys began to come up.
    key_rise: Option<f32>,
    /// The keys last seen under a list.
    steady: Vec<Action>,
    /// The page they are kept on through anything, if there is one.
    steady_page: &'static str,
    tabs: tabs::Tabs,
    /// How much of their width the labels of keys keep, to fit a sheet.
    squeeze: Option<f32>,
    // The pointer of the menu on show: its leftmost place, and how far it
    // was painted from there.
    arrow: Option<(Box2, destinations::Motion, i32)>,
    // Which of settings::TOWN_LISTS a town uses.
    town_list: usize,
    /// The view beside it, and whether that has to be painted again.
    scenery: scenery::Scenery,
    scenery_due: bool,
    departing: cards::Departing,
    effects_tail: u8,
    clearance: combat::Clearance,
    glow: [u8; 3],
    // The acting card's outline: its brightness, and whether one is drawn.
    pulse: crate::battle::Outline,
    // How bright the chosen battle command was drawn, and how far down.
    beat: (u16, i32),
    outline: Option<halo::Halo>,
    // The light on the cards of whom an item or a skill is for.
    care_light: crate::stock::Light,
    shines: Option<care::Shines>,
    lit_cards: Vec<(Box2, care::Shine)>,
    strip: strip::Strip,
    // Where the first of the framed keys drawn last begins.
    keys_from: i32,
    // Up to where something else stands in the slots without a key.
    keys_under: i32,
    // What the chosen move would do to the gauges of each card.
    changes: [[i32; 2]; 4],
    feedback: crate::battle::FeedbackQueue,
    impacts: cards::Impacts,

    crt: crt::Crt,
    openings: glass::Openings,
    /// The part of the canvas the backdrop is yet to be laid under.
    bare: Option<Box2>,
    /// How wide the sheet beside a portrait is where it meets the margin
    /// below, if it goes on there.
    foot: Option<i32>,
    /// What the game drew of the bars beside its portrait.
    bars: Vec<bars::Piece>,
    /// The last ones and when they went, and how much of them still shows.
    bars_gone: Option<(u64, Vec<bars::Piece>)>,
    bars_left: f32,
    /// The next ones, and the frames they show from.
    bars_due: std::collections::VecDeque<(u64, Vec<bars::Piece>)>,
    allot: allot::Allot,
    /// A kind of gear, and the pictures of what L and R turn to from it.
    gear_sides: (&'static str, [u16; 2]),
    /// The edge of the raised row that a light runs along.
    edge: Option<(Box2, shop::Glint)>,
    tick: u64,
    // The list on the portraits and whose it is, and when it appeared.
    list_shown: Option<(usize, Vec<crate::battle::Entry>)>,
    list_since: u64,
    // Each card's level tag as we drew it, and whether it was washed out.
    tags: [Option<(Vec<u8>, bool)>; 4],
    // Whether each card's header was washed out, as first drawn.
    grey_head: [bool; 4],
    conditions: roster::Conditions,
    lower: lower::Lower,
    reserve: reserve::Reserve,
    whispers: whisper::Whispers,
    heirs: heirs::Heirs,
    smirk: Option<crate::smirk::Art>,
    card_pixels: Pixmap,
    // Each card as last drawn, and what it was drawn from.
    card_cache: [Option<cards::Drawn>; 4],
    // What is the same on every card, bright and washed out.
    card_base: [Option<Pixmap>; 2],
    number: surface::Canvas,
    animation: [bool; 2],
    eye: Pixmap,
    terrain: crate::chart::Terrain,
    speakers: choice::Speakers,
    sign: navigator::SignFade,
    close_minimap: bool,
    map_panel: Option<(String, bool, Vec<u8>)>,
    /// The first row of the canvas a battle was last drawn on, and its end.
    battle_rows: Option<[u32; 2]>,
    hints: hints::Hints,
    hints_changed: bool,
    field_notice: Option<(&'static str, u64)>,
    name_prompt: [bool; 4],
    secondary: Vec<Action>,
    hint_hits: Vec<(Box2, Intent)>,
    hits: Vec<(Box2, Intent)>,
    previous: View,
    pub revision: u64,
    pub damage: Option<[[u32; 4]; 1]>,
    bindings: crate::desktop::bindings::Bindings,
    gamepad: Option<crate::desktop::Legends>,
}
impl Ui {
    #[cfg(test)]
    pub fn new(title: Option<&zakuro_fs::Title>, aspect: f32) -> Result<Self> {
        Self::with_pack(None, title, aspect, None)
    }
    pub fn with_pack(
        data: Option<&std::path::Path>,
        title: Option<&zakuro_fs::Title>,
        aspect: f32,
        pack: Option<std::sync::Arc<zakuro_gpu::pack::Pack>>,
    ) -> Result<Self> {
        let art = title
            .map(|t| crate::iv_art::Atlas::load(t, pack, data))
            .unwrap_or_default();
        Ok(Self {
            viewport: [extent(aspect).0 as i32, extent(aspect).1 as i32],
            previews: Default::default(),
            motion: Default::default(),
            actor_motion: Default::default(),
            reveal: Default::default(),
            rail: Default::default(),
            deck: Default::default(),
            scanned: Default::default(),
            closing_list: Default::default(),
            panel_turn: Default::default(),
            zoom: Default::default(),
            dismissal: Default::default(),
            list_motion: Default::default(),
            target_light: [0; 3],
            app_flash: Default::default(),
            history_flash: Default::default(),
            entrance: Default::default(),
            toll: None,
            popups: Default::default(),
            fade: Default::default(),
            kept: false,
            parting: None,
            glide: None,
            arriving: false,
            still: None,
            all_keys: false,
            plated: false,
            banded: false,
            key_rise: None,
            steady: Vec::new(),
            steady_page: "",
            tabs: Default::default(),
            squeeze: None,
            arrow: None,
            town_list: crate::settings::TOWN_MIRRORED,
            scenery: Default::default(),
            scenery_due: false,
            departing: Default::default(),
            effects_tail: 0,
            clearance: Default::default(),
            glow: [0; 3],
            pulse: Default::default(),
            beat: (0, 0),
            outline: None,
            care_light: Default::default(),
            shines: None,
            lit_cards: Vec::new(),
            strip: Default::default(),
            keys_from: 0,
            keys_under: 0,
            changes: Default::default(),
            feedback: Default::default(),
            impacts: Default::default(),

            crt: Default::default(),
            openings: Default::default(),
            bare: None,
            foot: None,
            bars: Vec::new(),
            bars_gone: None,
            bars_left: 0.,
            bars_due: Default::default(),
            allot: Default::default(),
            gear_sides: Default::default(),
            edge: None,
            tick: 0,
            list_shown: None,
            list_since: 0,
            tags: Default::default(),
            grey_head: Default::default(),
            conditions: Default::default(),
            lower: Default::default(),
            reserve: Default::default(),
            whispers: Default::default(),
            heirs: Default::default(),
            smirk: crate::smirk::Art::load(&art),
            card_pixels: Pixmap::new(77 * art.card_scale(), 128 * art.card_scale()).unwrap(),
            // As fine as the pack's digits.
            number: surface::Canvas {
                pixels: Pixmap::new(4 * 96, 4 * 44).unwrap(),
                zoom: 4.,
                shift: [0; 2],
            },
            card_cache: Default::default(),
            card_base: Default::default(),
            animation: [false; 2],
            eye: if art.hd_eyes() {
                Pixmap::new(128, 64)
            } else {
                Pixmap::new(32, 16)
            }
            .unwrap(),
            terrain: Default::default(),
            speakers: Default::default(),
            sign: Default::default(),
            close_minimap: true,
            map_panel: None,
            battle_rows: None,
            panel: camp::Panel::new(&art, aspect),
            art,
            iv_font: ink::Fonts::default(),
            canvas: surface::Canvas::new(),
            density: 1.,
            cjk: FontArc::try_from_slice(MENU_FONT)?,
            custom_font: None,
            strings: None,
            show_alignment: false,
            neutral_limit: 8,
            skills_on_portraits: false,
            full_length_cards: false,
            card_grow: cards::GROW,
            card_hold: 0,
            phases: Default::default(),
            clock: 0,
            clock_light: 0.,
            card_tick: 0,
            sprites: Default::default(),
            shake: Default::default(),
            drop: Default::default(),
            faces: Default::default(),
            vacated: Default::default(),
            leaving: Default::default(),
            emptied: Default::default(),
            unseen_until: Default::default(),
            lineup: Default::default(),
            swapped: false,
            worn: Default::default(),
            drops: Default::default(),
            guest_numbers: false,
            turn_now: 0,
            turn_fresh: true,
            had_order: false,
            auto_run: 0,
            actor_fix: None,
            menu_shade: false,
            undub: false,
            subtitles: Default::default(),
            translate: false,
            extended_text: false,
            font: FontArc::try_from_slice(LATIN_FONT)?,
            hints: Default::default(),
            hints_changed: false,
            field_notice: None,
            name_prompt: [false; 4],
            secondary: Vec::new(),
            hint_hits: Vec::new(),
            hits: Vec::new(),
            previous: View::Hidden,
            revision: 1,
            damage: None,
            bindings: Default::default(),
            gamepad: None,
        })
    }
    // The battle HUD is bottom-aligned instead of centred on taller
    // displays. Use the same origin for both compositors and input.

    /// Whether there are cards with moving lines and dots under them. The HUD
    /// is then drawn apart from the game picture, to leave room for those.
    pub fn has_crt(&self) -> bool {
        !self.crt.cards.is_empty()
    }

    /// Those lines and dots, in canvas pixels.
    pub fn crt_rects(&self) -> Vec<([f32; 4], u8)> {
        // Cards still sliding in are not yet where the effects would go.
        if self.entrance.sliding() {
            return Vec::new();
        }
        self.crt.rects(self.tick)
    }

    pub fn battle_inset(&self) -> i32 {
        match &self.previous {
            View::Battle(b) if b.mode != 2 || b.auto => (self.viewport[1] - 720) / 2,
            _ => 0,
        }
    }
    pub fn hit(&self, (x, y): (f32, f32), inspecting: bool) -> Option<Intent> {
        let (x, y) = (x * 1280., y * 720. - self.battle_inset() as f32);
        let hit = |hits: &[(Box2, Intent)]| {
            hits.iter()
                .rev()
                .find(|([l, t, w, h], _)| {
                    (*l as f32..(l + w) as f32).contains(&x)
                        && (*t as f32..(t + h) as f32).contains(&y)
                })
                .map(|v| v.1)
        };
        if let Some(hint) = hit(&self.hint_hits) {
            // The input poll can see release before the fade is painted.
            return inspecting.then_some(hint);
        }
        hit(&self.hits)
    }
    fn rect(&mut self, bounds: Box2, c: u32, a: u8) {
        fill::fill(&mut self.canvas, bounds, c, a);
    }
    pub fn localize(
        &mut self,
        locale: &str,
        text_locale: &str,
        strings: std::collections::BTreeMap<String, String>,
        font: Option<FontArc>,
    ) {
        self.extended_text = text_locale == "ja" || font.is_some();
        self.custom_font = font;
        self.translate = locale != "en" || !strings.is_empty();
        self.strings = Some(crate::i18n::Catalog::new(
            locale,
            strings.into_iter().collect(),
        ));
    }
    fn text(&mut self, b: Box2, c: u32, px: f32, s: &str) {
        self.align(b, c, px, s, 0.5)
    }
    fn align(&mut self, b: Box2, c: u32, px: f32, s: &str, align: f32) {
        let translated = self
            .strings
            .as_ref()
            .filter(|_| self.translate || s.contains('\x1f'))
            .map(|t| t.get(crate::i18n::binding(s)).into_owned());
        let s = translated.as_deref().unwrap_or(s);
        if !self.iv_font.label(&mut self.canvas, b, c, px, s, align) {
            self.fallback(b, c, px, s, align)
        }
    }
    fn fallback(&mut self, b: Box2, c: u32, px: f32, s: &str, align: f32) {
        let (_, grid) = self.canvas.parts();
        let zoom = grid.zoom;
        let [x, y, w, h] = grid.line(b);
        let px = px * zoom;
        let pad = 6. * zoom;
        let room = (w as f32 - 2. * pad).max(1.);
        let pick = |ch| {
            if self.font.glyph_id(ch).0 != 0 {
                &self.font
            } else if let Some(font) = self.custom_font.as_ref().filter(|f| f.glyph_id(ch).0 != 0) {
                font
            } else {
                &self.cjk
            }
        };
        let width = s
            .chars()
            .map(|ch| {
                let font = pick(ch).as_scaled(px);
                font.h_advance(font.glyph_id(ch))
            })
            .sum::<f32>();
        if width <= 0. {
            return;
        }
        let ratio = (room / width).min(1.);
        let font = self.font.as_scaled(px * ratio);
        let mut cursor = (x as f32 + pad + (w as f32 - 2. * pad - width * ratio) * align).round();
        let baseline = y as f32 + (h as f32 + font.ascent() + font.descent()) * 0.5;
        let col = c.to_be_bytes();
        let (across, down) = (self.canvas.width() as i32, self.canvas.height() as i32);
        let dst = self.canvas.data_mut();
        for ch in s.chars() {
            let font = pick(ch).as_scaled(px * ratio);
            let mut glyph = font.scaled_glyph(ch);
            glyph.position = point(cursor, baseline);
            cursor += font.h_advance(glyph.id);
            if let Some(g) = font.outline_glyph(glyph) {
                let origin = g.px_bounds().min;
                g.draw(|xx, yy, coverage| {
                    let (x, y) = (origin.x as i32 + xx as i32, origin.y as i32 + yy as i32);
                    if !(0..across).contains(&x) || !(0..down).contains(&y) {
                        return;
                    }
                    let off = (y * across + x) as usize * 4;
                    for (dst, src) in dst[off..off + 4]
                        .iter_mut()
                        .zip([col[1], col[2], col[3], 255])
                    {
                        *dst =
                            (*dst as f32 * (1. - coverage) + src as f32 * coverage).round() as u8;
                    }
                });
            }
        }
    }
    fn key(&self, p: Pad) -> &'static str {
        if matches!(self.previous, View::Name { phase: 2, .. }) {
            self.bindings.naming().legend(p, self.gamepad)
        } else {
            self.bindings.legend(p, self.gamepad)
        }
    }
    /// How many window pixels a step of the 1280x720 grid covers.
    pub fn density(&mut self, k: f32) {
        // Beyond 4K there is no finer art, only more to paint.
        let k = k.clamp(1., 3.);
        if self.density != k {
            self.hints_changed = true;
            // The next picture has another size.
            self.battle_rows = None;
        }
        self.density = k;
    }
    /// Pixels of `layer` to a step of the grid.
    pub fn show_alignment(&mut self, enabled: bool) {
        self.hints_changed |= self.show_alignment != enabled;
        self.show_alignment = enabled;
    }
    pub fn battle_ui(&mut self, modern: bool) {
        self.hints_changed |=
            self.skills_on_portraits == modern || self.full_length_cards != modern;
        self.skills_on_portraits = !modern;
        self.full_length_cards = modern;
    }
    pub fn crt_speed(&mut self, speed: usize) {
        self.crt.pace = crate::settings::CRT_SPEEDS[speed].1;
    }
    pub fn toggle_minimap(&mut self) {
        self.close_minimap = !self.close_minimap;
        self.hints_changed = true;
    }
    pub fn town_list(&mut self, design: usize) {
        self.hints_changed |= self.town_list != design;
        self.town_list = design;
    }
    pub fn map_see_through(&mut self, enabled: bool, always: bool) {
        self.hints_changed |= self.sign.see_through != enabled;
        self.sign.see_through = enabled;
        self.hints_changed |= self.sign.always != always;
        self.sign.always = always;
    }
    pub fn bindings(&mut self, bindings: crate::desktop::bindings::Bindings) {
        if self.bindings != bindings {
            self.bindings = bindings;
            self.hints_changed = true;
        }
    }
    pub fn prepare(
        &mut self,
        title: &zakuro_fs::Title,
        view: &View,
        m: &zakuro_core::memory::Memory,
        frame: u64,
    ) {
        self.iv_font.prepare(
            title,
            self.art.pack.as_deref(),
            self.extended_text.then_some(&m.text_codec),
        );
        let purchase = if matches!(view, View::Apps(v) if v.mode == 5) {
            crate::game::ptr(m, 0x43dc88)
                .and_then(|p| m.plain_read32(p + 0x49c))
                .map(f32::from_bits)
        } else {
            None
        };
        self.animation[0] |= self.app_flash.sample(frame, purchase);
        // They are behind the whole page, so a part of it is not enough.
        self.hints_changed |= self.sample_bars(frame);
        self.animation[1] |= self
            .history_flash
            .sample(frame, status::history_intensity(view, m));
        if self.undub {
            self.hints_changed |= self.subtitles.sample(m, view);
        }
        self.sample_dialogue_band(crate::game::dialogue_band_clear(m, view));
        self.sample_name_prompt(
            matches!(view, View::Name { phase: 2, .. }).then(|| crate::game::entry_prompt(m)),
        );
        self.hints_changed |= self.speakers.sample(view, &m.phys.fcram);
        self.sign.sample(matches!(view, View::Field(..)));
        self.hints_changed |= self.clearance.sample(view, self.viewport[1]);
        // The effect columns on the top screen finish fading eleven display
        // ticks after Back. Keep both cards and clickable rows off that image.
        let before = self.effects_tail;
        self.effects_tail = match view {
            View::Battle(b) if b.mode == 2 && !b.auto => 12,
            View::Battle(_) => before.saturating_sub(1),
            _ => 0,
        };
        self.hints_changed |= before != 0 && self.effects_tail == 0;
        self.animation[0] |= self.follow_phase(view, frame);
        self.follow_clock(
            crate::game::ptr(m, 0x439ca8)
                .filter(|_| matches!(view, View::Battle(_)))
                .and_then(|hud| m.plain_read32(hud + 0x252c))
                .map(f32::from_bits),
            frame,
        );
        self.target_light = if matches!(view, View::Battle(b) if b.enemies.is_some()) {
            let hud = crate::game::ptr(m, 0x439ca8);
            crate::targets::eye_light(|offset| m.plain_read32(hud? + offset), frame)
        } else {
            [0; 3]
        };
        let (context, row) = match view {
            View::Apps(v) => match (&v.confirm, v.sort) {
                (Some((_, row)), _) => (605, *row),
                (_, Some(row)) => (604, row),
                _ => (603, v.row),
            },
            View::Level(v) => (606, v.row),
            View::Allot(_, Some((_, row))) => (607, *row),
            View::Status(v) if matches!(v.content, crate::status::Content::Dismiss { .. }) => {
                (608, v.row)
            }
            View::Lesson(v) => (800 + v.stage as u64 * 128 + v.phase as u64, view.tag().1),
            View::FilePrompt(v) => (602, v.answers.as_ref().map_or(usize::MAX, |(_, i)| *i)),
            View::Files { row, .. } => (601, *row),
            View::Title {
                row, audio: false, ..
            } => (600, *row),
            View::Book(v) => {
                for entry in &v.rows {
                    self.art.prepare(title, entry.demon.id);
                }
                (800 + v.menu.len() as u64, v.focus)
            }
            View::Scan(v) => {
                for d in &v.parents {
                    self.art.prepare(title, d.id);
                }
                (760, v.display.current.unwrap_or(v.parents.len()))
            }
            View::Mido(v) => {
                for &id in &v.species {
                    self.art.prepare(title, id);
                }
                (700 + v.phase as u64, v.row)
            }
            View::Terminal(t) => (0x200000000, t.first + t.row),
            View::Town(t) => {
                if let Some(id) = t.image {
                    self.previews.entry(id).or_insert_with(|| {
                        crate::town::preview(title, id, self.art.pack.as_deref())
                    });
                }
                if self.scenery.sample(t.image, frame) {
                    self.scenery_due = true;
                }
                (0x100000000 + u64::from(t.area), t.row)
            }
            View::Challenges(q) => (
                500 + 2 * u64::from(q.main) + u64::from(q.sort.is_some()),
                q.sort.unwrap_or(q.start + q.row),
            ),
            View::Camp(c) => c
                .stock
                .sort
                .map_or((1 + c.labels.len() as u64, c.row), |row| (617, row)),
            View::SkillChange(v) => (if v.answers.is_some() { 611 } else { 610 }, v.tag().1),
            View::Choice { rows, row, .. } => (200 + rows.len() as u64, *row),
            View::Shop(v) if v.menu.is_some() => {
                let rows = v.menu.as_ref().map_or(0, |m| m.rows.len());
                (620 + rows as u64, v.cursor())
            }
            View::Battle(b) if !b.commands.is_empty() => (100 + b.actor as u64, b.row),
            _ => (0, 0),
        };
        let (list, entry) = match view {
            View::Battle(b) if !b.commands.is_empty() && !b.list.is_empty() => (
                1000 + b.mode as u64 * 4 + b.actor as u64,
                b.first + b.selected,
            ),
            _ => (0, 0),
        };
        // Sample motion on every tick, including sparse screenshot runs
        // and dropped presentations. Latch the last unsent change.
        if !matches!(view, View::Town(_)) {
            self.scenery.leave();
        }
        self.animation[0] |= self.motion.advance(context, row, frame);
        self.animation[1] |= self.list_motion.advance(list, entry, frame);
        self.animation[0] |= self.reveal.sample(view, frame);
        self.animation[0] |= self.rail.sample(view, frame);
        self.hints_changed |= self.scanned.sample(view);
        self.animation[0] |= self.closing_list.sample(view, frame);
        self.animation[0] |= self.panel_turn.sample(view, frame);
        self.hints_changed |= self.zoom.sample(view, frame);
        self.animation[0] |= self.popups.sample(view, frame);
        self.animation[0] |= self.tabs.sample(view, frame);
        let actor = match view {
            View::Battle(b) => b.command_actor().map_or(usize::MAX, |actor| {
                self.actor_fix
                    .filter(|(said, ..)| *said == actor)
                    .map_or(actor, |(.., shown)| shown)
            }),
            _ => usize::MAX,
        };
        self.animation[0] |= self.actor_motion.advance(1, actor, frame);
        self.animation[0] |= self.resize_cards(view, frame);
        self.animation[0] |= match self.toll {
            Some(way) => self.entrance.place(way),
            None => self.entrance.sample(view, m, frame),
        };
        let away = self.effects_tail > 0 || self.entrance.offscreen();
        let portraits = self.skills_on_portraits;
        self.animation[0] |= self.deck.sample(view, away, portraits, frame);
        self.animation[0] |= self.departing.sample(view, m, frame);
        self.feedback.sample(view, m, frame);
        let cards = match view {
            View::Camp(c) => c.targeting(),
            View::Status(v) => matches!(v.content, crate::status::Content::Roster { .. }),
            _ => false,
        };
        if cards {
            if let Some(grid) = crate::game::ptr(m, 0x43dcf0) {
                self.care_light = crate::stock::Light::read(grid, |a| m.plain_read32(a));
            }
        }
        self.hints_changed |= self.conditions.sample(view, m, frame);
        self.hints_changed |= self.reserve.sample(view, m, frame);
        self.hints_changed |= self.whispers.sample(view, frame);
        self.hints_changed |= self.heirs.sample(view, frame);
        self.terrain.prepare(title, m, self.art.pack.as_deref());
        let next = view.turn().and_then(|t| t.to.as_deref());
        for v in std::iter::once(view).chain(next) {
            match v {
                View::Status(v) => {
                    if let crate::status::Content::History { entries, first, .. } = &v.content {
                        for &(id, _) in entries.iter().skip(*first).take(36) {
                            self.art.prepare(title, id);
                        }
                    }
                }
                View::Mido(v) => v.species.iter().for_each(|&id| self.art.prepare(title, id)),
                View::Book(v) => {
                    for entry in &v.rows {
                        self.art.prepare(title, entry.demon.id);
                    }
                }
                _ => (),
            }
        }
        let members = match view {
            View::Status(v) => {
                if let crate::status::Content::Roster { slots, .. }
                | crate::status::Content::Dismiss { slots, .. } = &v.content
                {
                    for h in slots.iter().flatten() {
                        self.art.prepare(title, h.species);
                    }
                }
                return;
            }
            View::Skills(v) => {
                for skill in &v.list {
                    self.art.prepare(title, skill.caster.species);
                }
                return;
            }
            View::Battle(b) => {
                for (_, h) in &b.members {
                    self.art.prepare(title, h.species);
                    self.art.prepare_card(title, h.species);
                }
                return;
            }
            View::Camp(c) => {
                for h in c.reserves.iter().flatten() {
                    self.art.prepare(title, h.species)
                }
                &c.members
            }
            // The Camp menu shows every demon at once. Have them ready, one
            // at a time, rather than hold up its first frame.
            View::Town(_) | View::Field(..) if frame.is_multiple_of(8) => {
                if let Some(id) = crate::pages::owned(m).find(|&id| !self.art.has(id)) {
                    self.art.prepare(title, id);
                }
                return;
            }
            _ => return,
        };
        for (_, h) in members {
            self.art.prepare(title, h.species)
        }
    }
    fn plate(&mut self, [x, y, w, h]: Box2, active: bool) {
        let edge = if active { LIME } else { 0x778185 };
        self.rect([x - 2, y - 2, w + 4, h + 4], 0x030507, 207);
        self.rect([x, y, w, h], edge, if active { 253 } else { 168 });
        self.rect(
            [x + 1, y + 1, w - 2, h - 2],
            if active { 0x1d3518 } else { 0x070b10 },
            242,
        );
        self.art.sprite(
            &mut self.canvas,
            "partypanel",
            2,
            if w > 3 * h { 1 } else { 0 },
            [x + 1, y + 1, w - 2, h - 2],
            if active { 0.16 } else { 0.09 },
        );
        if active {
            self.rect([x + 1, y + 1, 4, h - 2], LIME, 255)
        }
    }
    fn commands(&mut self, labels: &[String], selected: usize, battle: bool, enabled: bool) {
        let (left, step) = if battle {
            (combat::command_left(labels.len()), 88)
        } else {
            camp::command_columns(labels.len())
        };
        let y = if battle {
            combat::COMMANDS - self.clearance.info_lift()
        } else {
            camp::COMMAND_END - 117
        };
        self.beat = (cards::beat(self.tick + self.clock), cards::dip(self.tick));
        // Behind a list the chosen one neither shines nor moves.
        let (light, dip) = if battle && !enabled {
            (0, cards::DEEPEST)
        } else {
            self.beat
        };
        // Those of Camp stand close, and the chosen one is over its neighbors.
        let mut order: Vec<_> = (0..labels.len()).collect();
        if !battle && selected < order.len() {
            order.remove(selected);
            order.push(selected);
        }
        for i in order {
            let label = &labels[i];
            let x = left + step * i as i32;
            // On its way in it is not chosen yet.
            let way = if battle {
                0.
            } else {
                self.rail.way(i, self.tick)
            };
            let at = x + (way * 4.).round() as i32;
            let active =
                i == selected && way == 0. && !(battle && self.deck.arriving(i, self.tick));
            // The guest leaves an empty Relic command focused. Depress it on
            // confirm without moving the hit box or opening a synthetic page.
            let empty =
                label == "Relic" && matches!(&self.previous, View::Camp(c) if c.relics_empty);
            let pressed = empty && self.hints.relic_press > 0;
            // The guest's choice jumps to the next button at once.
            let how = [active, active && !pressed, empty];
            let paint = |ui: &mut Self| {
                ui.command(label, [at, step, y], battle, how, (light, dip));
            };
            if battle {
                self.deck_button(i, [x - 6, y - 20, step + 12, 140], paint);
            } else {
                paint(self);
            }
            if enabled {
                self.hits.push((
                    if battle {
                        [x, y - 4, step, 116]
                    } else {
                        [x, camp::COMMAND_TOP, step, y + 112 - camp::COMMAND_TOP]
                    },
                    if battle {
                        Intent::Battle(i)
                    } else {
                        Intent::Camp(i)
                    },
                ))
            }
        }
        if battle {
            self.retired_buttons();
        }
    }
    /// One of them in the column at `x`, as wide as `step`, and whether it is
    /// chosen, raised and empty.
    pub(super) fn command(
        &mut self,
        label: &str,
        [x, step, y]: [i32; 3],
        battle: bool,
        [active, raised, empty]: [bool; 3],
        (light, dip): (u16, i32),
    ) {
        let lift = f32::from(raised);
        let alive = active && !empty;
        let side = if battle {
            74. + 25. * lift
        } else {
            87. + 28. * lift
        }
        .round() as i32;
        let floor = y + 112;
        // The button and its icon bob; the word stays where it is.
        let scale = if battle { 2.14 } else { 2.64 };
        let bob = if alive {
            ((dip - 1) as f32 * scale).round() as i32
        } else {
            0
        };
        let top = floor - side + bob;
        let cx = x + step / 2;
        let box2 = [cx - side / 2, top, side, side];
        let (bank, n) = if battle {
            ("battlelow", 221)
        } else {
            ("commandmenu", 34)
        };
        let opacity = if empty { 0.6 } else { 1. };
        if alive {
            self.art
                .lit_sprite(&mut self.canvas, bank, n + 1, box2, light);
        } else {
            self.art
                .sprite(&mut self.canvas, bank, 0, n + active as u16, box2, opacity);
        }
        // Its icon and word rise with it there, but stay the same size.
        let (size, icon) = if battle {
            (50, floor - 70 - 13 * active as i32 + bob)
        } else {
            (59, top + 5 + (16. * lift).round() as i32)
        };
        self.art.command(
            &mut self.canvas,
            label,
            battle,
            [cx - size / 2, icon, size, size],
            active,
        );
        let (width, height, rise) = if battle {
            (78, 26, 4 * active as i32)
        } else {
            let width = 92 + (30. * lift).round() as i32;
            (width, 31 + (10. * lift).round() as i32, 0)
        };
        let bounds = [cx - width / 2, floor - height - 2 - rise, width, height];
        if !self
            .art
            .caption(&mut self.canvas, label, battle, bounds, active)
        {
            self.iv_name(bounds, if active { 0 } else { 0xffffff }, label, 0.5);
        }
    }
    // Only the chosen command changes as it pulses and bobs.
    fn command_beat(&mut self, b: &crate::battle::Battle) {
        let now = (cards::beat(self.tick + self.clock), cards::dip(self.tick));
        if b.mode != 1 || b.commands.is_empty() || now == self.beat {
            return;
        }
        let y = (combat::COMMANDS - self.clearance.info_lift()) as u32;
        let left = combat::command_left(b.commands.len()).max(6) as u32;
        let right = left + 88 * b.commands.len() as u32;
        self.clear_patch([left - 6, y + 11, right + 6, y + 116]);
        self.hits.retain(|(_, h)| !matches!(h, Intent::Battle(_)));
        self.commands(&b.commands, b.row, true, true);
    }
    /// The same for Camp. The rest stays as it is.
    fn camp_beat(&mut self, c: &crate::camp::Camp) {
        let now = (cards::beat(self.tick), cards::dip(self.tick));
        if now == self.beat
            || c.targeting()
            || c.stock.sort.is_some()
            || c.row >= c.labels.len()
            || c.empty_relic_selected()
        {
            return;
        }
        let (left, step) = camp::command_columns(c.labels.len());
        let x = left + step * c.row as i32;
        let reach = camp::COMMAND_REACH;
        self.camp_commands(c, [x - reach, x + step + reach]);
    }
    /// Paint the commands of Camp over again, and send those columns on.
    fn camp_commands(&mut self, c: &crate::camp::Camp, columns: [i32; 2]) {
        let [l, r] = columns.map(|x| x.clamp(0, 1280) as u32);
        let (top, end) = (camp::COMMAND_TOP as u32, camp::COMMAND_END as u32);
        let columns = [l, top, r - l, end - top].map(|v| v as i32);
        let [x, y, w, h] = place(columns, self.canvas.zoom).map(|v| v as u32);
        self.damage = Some([[x, y, x + w, y + h]]);
        self.revision += 1;
        let area = [0, top as i32, 1280, (end - top) as i32];
        let [_, top, wide, rows] = place(area, self.canvas.zoom).map(|v| v as usize);
        self.canvas.data_mut()[top * wide * 4..(top + rows) * wide * 4].fill(0);
        self.page(area);
        self.hits.retain(|(_, h)| !matches!(h, Intent::Camp(_)));
        self.command_rail();
        self.commands(&c.labels, c.row, false, c.stock.phase != 0);
    }
    fn skill_rank(&mut self, right: i32, mid: i32, rank: u8) {
        if rank > 0 {
            let plate = [right - 22, mid, 22, 15];
            self.rect(plate, 0, 228);
            self.iv_number(plate, 0xa6ff00, &format!("+{rank}"), 0.);
        }
    }
    fn move_row(&mut self, entry: &crate::battle::Entry, area: Box2, on: bool) {
        self.move_ink(entry, area, on, false);
    }
    fn move_ink(&mut self, entry: &crate::battle::Entry, area: Box2, on: bool, dim: bool) {
        self.colored_row(
            entry,
            area,
            on,
            if dim {
                0x626264
            } else if on {
                0xffffff
            } else {
                0
            },
        );
    }
    fn colored_row(&mut self, entry: &crate::battle::Entry, area: Box2, on: bool, color: u32) {
        let [x, y, w, h] = area;
        if on {
            self.rect(area, 0x000000, 255);
            self.rect([x, y + h - 3, w, 3], 0xc3080a, 255);
        } else {
            self.art
                .sprite(&mut self.canvas, "common", 0, 0, area, 0.89);
            self.art
                .sprite(&mut self.canvas, "partypanel", 2, 0, area, 0.12);
        }
        let mid = y + h / 2;
        if let Some(icon) = entry.icon {
            self.tile(icon, [x + 9, mid, 30], on);
        }
        self.skill_rank(x + 44, mid, entry.rank);
        let right = x + w - 7;
        let cost = entry.detail.strip_suffix(" MP");
        let label_width = w - if cost.is_some() {
            121
        } else if entry.detail.is_empty() {
            50
        } else {
            108
        };
        let label_h = if on { 30 } else { 26 };
        self.iv_text(
            [x + 44, mid - label_h / 2, label_width, label_h],
            color,
            &entry.name,
            0.,
        );
        if let Some(cost) = cost {
            self.close_cost([right, mid], [2.4, glass::PLATE], cost, on);
        } else if let Some(n) = entry.detail.strip_prefix('×') {
            let fg = if on { 0xffffff } else { 0 };
            // The letter: the sign has only a coarse strike.
            self.iv_name([right - 52, mid - 11, 26, 22], fg, "x", 0.);
            self.iv_number([right - 35, mid - 12, 35, 24], fg, n, 1.);
        } else if !entry.detail.is_empty() {
            self.iv_name(
                [right - 64, mid - 11, 64, 22],
                if on { 0xffffff } else { 0 },
                &entry.detail,
                1.,
            );
        }
    }
    fn clear_patch(&mut self, [l, t, r, b]: [u32; 4]) {
        let bounds = [l, t, r - l, b - t].map(|v| v as i32);
        let [x, y, w, h] = place(bounds, self.canvas.zoom).map(|v| v as u32);
        let bounds = [x, y, x + w, y + h];
        self.damage = Some([bounds]);
        let [l, t, r, b] = bounds.map(|v| v as usize);
        let wide = self.canvas.width() as usize;
        for row in self
            .canvas
            .data_mut()
            .chunks_exact_mut(wide * 4)
            .take(b)
            .skip(t)
        {
            row[l * 4..r * 4].fill(0);
        }
        self.revision += 1;
    }
    pub fn field_status(&mut self, text: &'static str, frame: u64) {
        self.field_notice = Some((text, frame + 100));
        self.hints_changed = true;
    }
    fn paint(&mut self, view: &View, frame: u64, pad: Option<crate::desktop::Legends>) {
        if self
            .field_notice
            .is_some_and(|(_, end)| frame >= end || !matches!(view, View::Field(..)))
        {
            self.field_notice = None;
            self.hints_changed = true;
        }
        self.tick = frame;
        let [buttons, grid] = std::mem::take(&mut self.animation);
        let sign_changed = self.sign.changed();
        // Coming in, a town is painted whole.
        let scene = std::mem::take(&mut self.scenery_due) && matches!(view, View::Town(_));
        let whole = self.popups.opened(popup::Kind::Town) >= popup::Kind::Town.full();
        let moving = buttons || grid || sign_changed || (scene && !whole);
        let old_glow = self.glow;
        self.glow = self.target_light;
        let pulse = self.feedback.outline();
        let pulsed = std::mem::replace(&mut self.pulse, pulse) != pulse
            && self.outline.is_some()
            && matches!(view, View::Battle(_));
        let alone = pulsed && self.halo_is_free();
        // Repaint each tick while a list is fading in.
        let listing = self.list_shown.is_some()
            && frame.saturating_sub(self.list_since) <= cards::LIST_SETTLED
            && matches!(view, View::Battle(_));
        let pop_changed = self.feedback.latch()
            | (pulsed && !alone)
            | listing
            | std::mem::take(&mut self.impacts.changed)
            | std::mem::take(&mut self.hints_changed);
        if !pop_changed && moving && self.previous == *view && self.gamepad == pad {
            match view {
                View::Status(v) if grid && !buttons && self.refresh_history_focus(v) => return,
                View::Battle(b)
                    if self.effects_tail == 0
                        && !self.skills_on_portraits
                        && grid
                        && b.total <= 6
                        && self.clearance.info_lift() == 0
                        && !buttons
                        && !b.list.is_empty()
                        && !b.commands.is_empty() =>
                {
                    let [top, end] = [342, 643].map(|y| y - strip::ROOM as u32);
                    self.clear_patch([900, top, 1234, end]);
                    self.hits.retain(|(_, h)| !matches!(h, Intent::Move(_)));
                    self.battle_grid(b);
                    return;
                }
                View::Camp(c) if buttons && !c.labels.is_empty() && c.stock.sort.is_none() => {
                    self.camp_commands(c, [0, 1280]);
                    return;
                }
                _ => (),
            }
        }
        if !moving && !pop_changed && self.previous == *view && self.gamepad == pad {
            let since = self.revision;
            if let View::Shop(v) = view {
                self.shop_shine(v, true);
            }
            self.step_lower();
            self.damage = self.damage.filter(|_| !scene);
            self.step_arrow();
            if scene {
                self.step_scenery();
            }
            match view {
                View::Battle(b) => self.command_beat(b),
                View::Camp(c) => {
                    self.camp_beat(c);
                    self.step_light();
                }
                View::Apps(_)
                | View::Inventory(_)
                | View::Challenges(_)
                | View::Skills(_)
                | View::Lesson(_)
                | View::SkillChange(_)
                | View::Status(_) => self.step_light(),
                View::Shop(_) => self.step_light(),
                // The line comes with the list.
                View::Mido(v) if v.topics() && self.panel_turn.settled() => self.step_light(),
                View::Mido(v) if !v.topics() => self.step_mido(v),
                View::Book(v) if v.away.is_none() => self.step_light(),
                _ => (),
            }
            if old_glow != self.glow {
                if let View::Battle(b) = view {
                    if let Some(t) = b.enemies.as_ref().filter(|t| self.show_targets(t)) {
                        let lift = self.clearance.info_lift() as u32;
                        // Up to the keys on the right.
                        self.clear_patch([516, 666 - lift, 960, 708 - lift]);
                        self.hits.retain(|(_, h)| !matches!(h, Intent::Enemy(_)));
                        self.target_strip(t);
                    }
                }
            }
            if matches!(view, View::Battle(_)) {
                self.step_light_since(since);
                self.step_strip(since);
            }
            if alone {
                self.step_halo(since);
            }
            self.step_shines(since);
            return;
        }
        // The map alone can move every tick. Keep stationary controls
        // and their hit regions, and upload only the map's changed bounds.
        if let (View::Field(before, old), View::Field(now, new)) = (&self.previous, view) {
            if !pop_changed
                && !before.open
                && !now.open
                && before.failed == now.failed
                && before.atlas == now.atlas
                && self.terrain.ready(now)
                && old == new
                && self.gamepad == pad
            {
                self.clear_patch([950, 60, 1259, 321]);
                self.chart(now, &[]);
                if !now.failed && !new.is_empty() {
                    self.mini_hit();
                }
                self.previous = view.clone();
                return;
            }
        }
        self.retire_page(view, frame);
        self.hold_deck(view);
        self.outline = None;
        self.shines = None;
        if !matches!(view, View::Battle(_)) {
            self.strip = Default::default();
        }
        self.damage = None;
        self.previous = view.clone();
        self.gamepad = pad;
        self.revision += 1;
        self.canvas.restart(self.density);
        self.crt.clear();
        self.drop_openings();
        self.foot = None;
        self.edge = None;
        self.hits.clear();
        self.secondary.clear();
        self.hint_hits.clear();
        self.arrow = None;
        self.paint_leaving(frame);
        if !matches!(view, View::Mido(v) if popup::Kind::mido(v) != popup::Kind::Other) {
            self.mido_rest();
        }
        match view {
            View::FilePrompt(v) => self.file_prompt(v),
            View::FileTransfer { saving, step } => self.transfer(*saving, *step),
            View::Files {
                slots,
                row,
                saving,
                empty,
            } => {
                self.files(slots, *row, *saving, empty);
            }
            View::Town(v) => self.town(v),
            View::Terminal(v) => self.terminal(v),
            View::Transit(to, keys) => self.transit(to, keys),
            View::Challenges(v) => self.challenges(v),
            View::Camp(c) => self.camp(c),
            View::PlayLog(v) => self.play_log(v),
            View::Difficulty(v) => self.difficulty(v),
            View::Inventory(v) => self.inventory(v),
            View::Status(v) => self.status(v),
            View::RosterExit { sheet, age } => self.roster_exit(sheet, *age),
            View::Shop(v) => self.shop(v),
            View::Book(v) => self.book(v),
            View::Mido(v) => self.mido(v),
            View::Scan(v) => self.scan(v),
            View::Skills(v) => self.skills(v),
            View::Apps(v) => self.apps(v),
            View::SkillChange(v) => self.change_skill(v),
            View::Lesson(v) => self.lesson(v),
            View::Battle(b) => self.battle(b),
            View::ResultNext => {
                self.reserve_strip();
                self.actions_at(&[Action(Pad::A, "Next")], 795, 14);
            }
            View::Level(_) => self.points(),
            View::Allot(v, answers) => {
                self.points();
                if let Some((rows, row)) = answers {
                    self.page_answers(rows, *row);
                }
                self.actions(&v.keys);
            }
            View::AppAward(_, keys) => {
                self.lower_points();
                self.actions(keys);
            }
            View::Hidden => self.leaving_deck(),
            View::Field(c, a) => {
                self.chart(c, a);
                if let Some((text, _)) = self.field_notice {
                    self.rect([420, 40, 440, 38], 0x080808, 228);
                    self.iv_name([430, 47, 420, 24], 0xb6ff40, text, 0.5);
                }
            }
            View::Actions(a) if a.iter().any(|key| key.1 == "Skip") => {
                // Transit also publishes Skip. Only Scan owns a fusion caption.
                self.actions_at(a, 1252, 660);
            }
            View::Actions(a) => {
                self.leaving_deck();
                self.actions(a);
                self.prologue();
            }
            View::Engage(phase) => self.engage(*phase),
            View::Choice {
                battle,
                elevator,
                held,
                rows,
                row,
                keys,
                help,
                ..
            } => {
                if keys.iter().any(|a| a.1 == "Quest") {
                    self.facility(rows, *row, held.as_ref(), help, keys);
                    return;
                }
                self.actions(keys);
                if let crate::game::ChoiceHelp::Restart(lines) = help {
                    let labels = rows.iter().map(|s| vec![s.as_str()]).collect::<Vec<_>>();
                    self.answer_rows(&labels, *row, [320, 130, 640, 56], false);
                    let area = [316, 304, 648, 86];
                    self.enter_page(popup::Kind::Answers, area, |ui| ui.travel_help(area, lines));
                } else if let Some(floor) = elevator {
                    self.elevator(floor, rows, *row);
                } else {
                    self.choice(rows, *row, held.as_ref(), *battle);
                }
            }
            View::Title {
                row,
                rows,
                help,
                audio,
                levels,
            } => self.title_menu(rows, *row, help, *audio, *levels),
            View::Name { phase: 4, .. } => {
                self.actions(&[Action(Pad::B, "Cancel"), Action(Pad::A, "OK")])
            }
            View::Name { keys, row, .. } => self.name_entry(keys, *row),
        }
    }
    pub fn capture(
        &self,
        (pixels, w, h): &zakuro_core::Screen,
        aspect: f32,
        layout: f32,
    ) -> Pixmap {
        let (width, height) = extent(layout);
        let (ow, oh) = extent(aspect);
        let mut out = Pixmap::new(width, height).unwrap();
        let src = PixmapRef::from_bytes(pixels, *w, *h).unwrap();
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };
        let regions = self.regions();
        if regions.is_empty() {
            out.draw_pixmap(
                0,
                0,
                src,
                &paint,
                Transform::from_scale(width as f32 / *w as f32, height as f32 / *h as f32),
                None,
            );
        } else {
            out.fill(tiny_skia::Color::BLACK);
            for scene::Region {
                source: [sx, sy, sw, sh],
                dest: [x, y, rw, rh],
            } in regions
            {
                let edge = |x: i32, n: u32, k: u32| (x as u32 * n + k / 2) / k;
                let (l, t) = (edge(sx, *w, 400), edge(sy, *h, 240));
                let (r, b) = (edge(sx + sw, *w, 400), edge(sy + sh, *h, 240));
                let area = tiny_skia::IntRect::from_xywh(l as i32, t as i32, r - l, b - t).unwrap();
                let tile = src.clone_rect(area).unwrap();
                let transform =
                    Transform::from_scale(rw as f32 / (r - l) as f32, rh as f32 / (b - t) as f32)
                        .post_translate(
                            x as f32 + (width - 1280) as f32 * 0.5,
                            y as f32 + (height - 720) as f32 * 0.5,
                        );
                out.draw_pixmap(0, 0, tile.as_ref(), &paint, transform, None);
            }
        }
        for sheet in self.sheets() {
            let layer = sheet.pixels;
            let (x, y) = (
                ((width - layer.width()) / 2) as i32,
                ((height - layer.height()) / 2) as i32 + sheet.inset,
            );
            let (lw, lh) = (layer.width(), layer.height());
            let whole = |s: fade::Squares| s.areas().collect();
            let areas = sheet.squares.map_or(vec![sheet.area], whole);
            let at = |part: f32, of: u32| (part * of as f32).round() as u32;
            let paint = PixmapPaint {
                opacity: sheet.opacity,
                ..Default::default()
            };
            for [l, t, r, b] in areas {
                let (l, t, r, b) = (at(l, lw), at(t, lh), at(r, lw), at(b, lh));
                let (left, top) = (l as i32, t as i32);
                let area = tiny_skia::IntRect::from_xywh(left, top, r - l, b - t).unwrap();
                let tile = layer.clone_rect(area).unwrap();
                let (x, y) = (x + left + (sheet.shift * lw as f32).round() as i32, y + top);
                out.draw_pixmap(x, y, tile.as_ref(), &paint, Transform::identity(), None);
            }
        }
        if (ow, oh) == (width, height) {
            return out;
        }
        let mut fitted = Pixmap::new(ow, oh).unwrap();
        fitted.fill(tiny_skia::Color::BLACK);
        let k = (ow as f32 / width as f32).min(oh as f32 / height as f32);
        let t = Transform::from_scale(k, k).post_translate(
            (ow as f32 - width as f32 * k) * 0.5,
            (oh as f32 - height as f32 * k) * 0.5,
        );
        fitted.draw_pixmap(0, 0, out.as_ref(), &paint, t, None);
        fitted
    }
}

pub fn extent(aspect: f32) -> (u32, u32) {
    let width = if aspect > 1.8 {
        (720. * aspect).round() as u32
    } else {
        1280
    };
    let height = (width as f32 / aspect).round() as u32;
    (width, height)
}
