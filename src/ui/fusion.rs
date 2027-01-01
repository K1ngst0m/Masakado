//! Mido's pages on the scene: his menu, the conditions of a search and what
//! it found. They are beside his head and above what he says, and in all else
//! as on the lower screen.
use super::popup::Kind;
use super::*;
use crate::mido::{Demon, Page};

pub(super) const ORANGE: u32 = 0xf79600;
pub(super) const GREEN: u32 = 0x73df21;
/// A level that is too high, and a name that cannot be had.
pub(super) const TOO_HIGH: u32 = 0xe3181c;
pub(super) const OUT: u32 = 0x6b696b;
const WHITE: u32 = 0xfcfafc;
/// The line below a white band, and the gray between two.
const LINE: u32 = 0x3c3a3c;

/// All his menus are on one side of him. He leans to the other, and the
/// longest way his head swings back, at 16:10, ends before this.
pub(super) const LEFT: i32 = 862;
pub(super) const WIDE: i32 = 404;
/// Where all of them end, and how high the help below them is.
pub(super) const END: i32 = 370;
pub(super) const HELP: i32 = 64;
const ROW: i32 = 54;
const ROWS: i32 = 80;
const TILES: [i32; 2] = [ROWS + 3 * ROW, END - ROWS - 3 * ROW];
const TILE: i32 = 90;

/// The search.
const SEARCH: i32 = LEFT;
const SPAN: i32 = WIDE;
const FIELD: i32 = 38;
const FIELDS: i32 = 60;
/// Where a condition has what it is set to, and how wide that is.
const VALUE: [i32; 2] = [SEARCH + 180, 186];
const FOUND: i32 = 82;
const STEP: i32 = 36;

/// The cards in their one row. How far along they are is below them, and then
/// the help at the height it has on the other pages.
const CARD: [i32; 2] = [97, 152];
const GAP: i32 = 5;
const CARDS: i32 = END - 28 - 9 - CARD[1];

/// Where a card is, of so many.
fn card_of(n: usize, i: usize) -> Box2 {
    let [w, h] = CARD;
    let all = n as i32 * (w + GAP) - GAP;
    [LEFT + (WIDE - all) / 2 + i as i32 * (w + GAP), CARDS, w, h]
}

impl Ui {
    /// The name of a page, in the one bold line it has.
    pub(super) fn bold(&mut self, [x, y, w, h]: Box2, color: u32, s: &str, align: f32) {
        for aside in [0, 1] {
            self.iv_name([x + aside, y, w - 1, h], color, s, align);
        }
    }

    /// A line that is narrower if there is not enough room for it.
    pub(super) fn fitted(&mut self, b @ [_, _, w, h]: Box2, color: u32, s: &str) {
        if self.name_width(s, h).unwrap_or(0) > w {
            self.iv_narrow(b, color, s);
        } else {
            self.iv_text(b, color, s, 0.);
        }
    }

    fn panel_title(&mut self, [x, y, w]: [i32; 3], title: &str) {
        self.rect([x, y, w, 36], 0, 255);
        self.bold([x + 12, y + 5, w - 24, 27], ORANGE, title, 0.);
    }

    /// Up to which level a demon can be fused.
    pub(super) fn possible(&mut self, [right, y]: [i32; 2], limit: u8) {
        self.iv_number([right - 30, y, 30, 22], PAPER, &limit.to_string(), 1.);
        self.bold([right - 54, y + 1, 26, 21], ORANGE, "Lv.", 0.);
        self.iv_name([right - 222, y + 1, 160, 21], PAPER, "Fusion Possible:", 1.);
    }

    /// The orange bar with what each column is.
    pub(super) fn columns(&mut self, bar @ [_, y, _, h]: Box2, names: &[(i32, i32, &str)]) {
        self.rect(bar, ORANGE, 255);
        for &(x, w, name) in names {
            let tall = (h - 2).min(23);
            self.iv_text([x, y + (h - tall) / 2, w, tall], 0, name, 0.5);
        }
    }

    /// A list's own place on the scene: gray, with a white band for each row.
    fn banded(&mut self, [x, y, w, h]: Box2) {
        self.rect([x, y, w, h], 0x8e8c8e, 226);
    }
    fn white_band(&mut self, [x, y, w, h]: Box2) {
        self.rect([x, y, w, h], 0xf4f2f4, 255);
        self.rect([x, y + h, w, 2], LINE, 255);
    }

    /// The raised row of a list, with its light.
    pub(super) fn raised_row(&mut self, b @ [x, y, w, h]: Box2, glint: shop::Glint) {
        for ring in [2, 1] {
            let all = [x - ring, y - ring, w + 2 * ring, h + 2 * ring];
            self.rect(all, PAPER, 90);
        }
        self.rect(b, 0, 255);
        self.lit_edge([x, y + h - 6, w, 4], glint);
    }

    pub(super) fn panel_help(&mut self, help: &[String; 2]) {
        self.help_box([LEFT, END, WIDE, HELP]);
        for (i, line) in help.iter().enumerate() {
            let y = END + 6 + 27 * i as i32;
            self.help_line([LEFT + 12, y, WIDE - 20, 26], line);
        }
    }

    /// One of his pages down to the box of help, which all of them share.
    /// Without its cursor if it is not `lit`.
    pub(super) fn mido_body(&mut self, v: &Page, lit: bool) {
        match Kind::mido(v) {
            Kind::Lobby => self.lobby(v, lit),
            Kind::Topics => self.topic_list(v, lit),
            Kind::Found => self.found(v, lit),
            _ => self.search(v),
        }
    }

    /// A line of the help. What comes after a star is red.
    fn help_line(&mut self, b @ [x, y, w, h]: Box2, line: &str) {
        let wide = |ui: &Self, s: &str| ui.name_width(s, h).unwrap_or(0);
        let star = line.find('*').filter(|_| !self.translate);
        let Some((text, note)) = star.map(|at| line.split_at(at)) else {
            return self.fitted(b, 0x201e20, line);
        };
        // Both are as narrow as the whole line has to be.
        let all = wide(self, line).max(1);
        let from = wide(self, text) * w.min(all) / all;
        self.fitted([x, y, from, h], 0x201e20, text);
        self.fitted([x + from, y, w.min(all) - from, h], 0xa81c24, note);
    }

    // ------------------------------------------- Beside a demon's portrait

    /// A row on the scene itself. Like the bars of the stats above it, it
    /// comes from the edge of the screen and has a shadow.
    pub(super) fn row_plate(&mut self, [x, y, w, h]: Box2) {
        let b @ [x, y, w, h] = [x, y + 1, w, h - 4];
        self.rect([x + 2, y + 2, w, h], 0, 110);
        self.rect(b, 0xa9a7a9, 255);
        self.rect([x, y, w - 1, h - 1], WHITE, 255);
    }

    /// One there is nothing on yet, or that is not open yet.
    pub(super) fn bare_plate(&mut self, [x, y, w, h]: Box2, locked: bool) {
        let b = [x, y + 1, w, h - 4];
        if locked {
            self.rect(b, 0x1c1a1c, 150);
        } else {
            self.rect(b, WHITE, 120);
        }
    }

    /// The help, framed like the plate with the experience up to the next
    /// level, and the keys on the game's own band.
    pub(super) fn fusion_foot(&mut self, help: &[String; 2], keys: &[Action]) {
        let [top, tall] = glass::BAND;
        self.rect([0, top, 520, tall], 0, 255);
        if help.iter().any(|line| !line.is_empty()) {
            self.fusion_box(help);
        }
        self.footer_keys(520, keys);
    }

    pub(super) fn fusion_box(&mut self, help: &[String; 2]) {
        let [x, y, w, _] = self.framed_box();
        for (i, line) in help.iter().enumerate() {
            let at = [x + 11, y + 4 + 23 * i as i32, w - 20, 24];
            self.fitted(at, 0x201e20, line);
        }
    }

    fn framed_box(&mut self) -> Box2 {
        let all @ [x, y, w, h] = [8, glass::FOOT + 2, 500, 54];
        self.rect([x + 2, y + 2, w, h], 0, 110);
        self.rect([x, y, w, h], 0x6e6e72, 255);
        self.rect([x + 3, y + 3, w - 6, h - 6], WHITE, 255);
        all
    }

    /// The same below the demons one was made of: the race and the name of
    /// the one the cursor is on, or what there is to say of an order.
    pub(super) fn history_box(&mut self, help: &[String; 2]) {
        let Some((race, name)) = help[0].split_once("    ") else {
            return self.fusion_box(help);
        };
        let [x, y, w, h] = self.framed_box();
        let (tall, left) = (28, x + 15);
        let top = y + (h - tall) / 2;
        let about = race.chars().count() as i32 * tall / 2;
        let wide = self.name_width(race, tall).unwrap_or(about).min(w / 2);
        self.fitted([left, top, wide, tall], 0x7b4a00, race);
        let next = left + wide + 18;
        self.fitted([next, top, x + w - 15 - next, tall], 0x201e20, name);
    }

    /// The flag of a demon that was never had.
    pub(super) fn new_flag(&mut self, [x, y, w]: [i32; 3]) {
        // It is 36 by 12 on the lower screen, and its word 29 by 10.
        let part = |n: i32| (n * w + 18) / 36;
        let all = [x, y, w, part(12)];
        let shade = [x + part(1).max(1), y + part(1).max(1), w, part(12)];
        let word = [x + part(2), y + part(1), part(29), part(10)];
        for (index, b, tone) in [
            (84, shade, 0x2a2829),
            (84, all, 0xce0000),
            (86, word, 0xffeb39),
        ] {
            self.toned("fusion", 0, index, b, tone);
        }
    }

    /// The eyes of one in the stock are as dark as it is when it has fallen.
    pub(super) fn fusion_eye(&mut self, d: &Demon, rect: Box2) {
        if d.name == "???" {
            // First cell of faceiconall: the blue unidentified demon.
            self.art.eye_key(&mut self.canvas, 1, rect, 1.);
            return;
        }
        if d.fallen {
            self.dark_eye(d.id, rect);
        } else {
            self.art.eye(&mut self.canvas, d.id, rect, 1.);
        }
        if d.stock {
            self.stock_mark(rect);
        }
    }

    /// Two demons and what comes of them, on a line from `x` on.
    pub(super) fn recipe(
        &mut self,
        [x, mid, tall]: [i32; 3],
        pair: &[Demon; 2],
        result: &Demon,
        on: bool,
    ) {
        let (wide, gap) = (2 * tall, 3 * tall / 4);
        let eye = |i: i32| [x + (wide + gap) * i, mid - tall / 2, wide, tall];
        let tone = if on { PAPER } else { 0x5a585a };
        for (i, sign) in [101, 102].into_iter().enumerate() {
            let size = gap * 3 / 4;
            let [l, ..] = eye(i as i32);
            let b = [l + wide + (gap - size) / 2, mid - size / 2, size, size];
            self.toned("fusion", 0, sign, b, tone);
        }
        for (i, d) in pair.iter().enumerate() {
            self.fusion_eye(d, eye(i as i32));
        }
        let [l, t, w, h] = eye(2);
        self.fusion_eye(result, [l, t, w, h]);
        if on {
            let by = tall / 8;
            let frame = [l - by, t - by, w + 2 * by, h + 2 * by];
            self.toned("fusion", 0, 89, frame, GREEN);
        }
    }

    // ------------------------------------------------------------ The menu

    fn lobby(&mut self, v: &Page, lit: bool) {
        self.panel_title([LEFT, 20, WIDE], "Recommended");
        self.possible([LEFT + WIDE - 8, 27], v.limit);
        let names = [
            (14, 48, "1st"),
            (80, 48, "2nd"),
            (134, 60, "Result"),
            (200, 30, "LV"),
            (226, 64, "Race"),
            (290, 60, "Name"),
        ];
        let names = names.map(|(x, w, name)| (LEFT + x, w, name));
        self.columns([LEFT, 56, WIDE, ROWS - 56], &names);
        self.banded([LEFT, ROWS, WIDE, 3 * ROW]);
        let count = v.pairs.len().min(v.results.len()).min(3);
        for (i, (pair, d)) in v.pairs.iter().zip(&v.results).take(count).enumerate() {
            let y = ROWS + ROW * i as i32;
            let band = [LEFT, y + 17, WIDE, 29];
            self.white_band(band);
            let mid = y + 32;
            self.recipe([LEFT + 14, mid, 24], pair, d, false);
            let level = [LEFT + 194, mid - 12, 30, 24];
            self.iv_number(level, 0, &d.level.to_string(), 1.);
            self.fitted([LEFT + 231, mid - 11, 58, 22], 0x7b4a00, &d.race);
            self.fitted([LEFT + 292, mid - 11, 108, 22], 0, &d.name);
            if v.unregistered.get(i) == Some(&true) {
                self.new_flag([LEFT + 284, y + 1, 54]);
            }
            if v.lobby().is_some() {
                let row = [LEFT, y, WIDE, ROW];
                self.hits.push((row, Intent::Preview(i)));
            }
        }
        if count == 0 {
            self.white_band([LEFT, ROWS + ROW + 10, WIDE, 29]);
            let line = [LEFT + 6, ROWS + ROW + 13, WIDE - 12, 25];
            self.iv_text(line, 0, "There are no candidates.", 0.5);
        }
        self.lobby_tiles(v, lit);
    }

    fn lobby_tiles(&mut self, v: &Page, lit: bool) {
        let [top, tall] = TILES;
        self.rect([LEFT, top, WIDE, tall], 0xf4f2f4, 236);
        self.beat = (cards::beat(self.tick + self.clock), cards::dip(self.tick));
        let labels = &v.rows;
        let ways = !v.pairs.is_empty();
        // Four of them need the room beside the arrows.
        let room = WIDE - if ways && labels.len() > 3 { 34 } else { 0 };
        let left = LEFT + (room - TILE * labels.len() as i32) / 2;
        let floor = top + tall - 5;
        if ways {
            let lift = cards::dip(self.tick) - 1;
            self.ways([LEFT + WIDE - 19, top + tall / 2], lift);
        }
        // The chosen one is over its neighbors.
        for on in [false, true] {
            for (i, label) in labels.iter().enumerate() {
                let way = self.rail.way(i, self.tick);
                // On its way in it is not chosen yet.
                if (lit && i == v.row && way == 0.) != on {
                    continue;
                }
                let x = left + TILE * i as i32;
                // It comes from beyond the panel.
                let right = (way * WIDE as f32 / 320.).round() as i32;
                self.mido_tile(label, [x + TILE / 2 + right, floor], 2.4, on);
                self.hits.push(([x, top, TILE, tall], Intent::Camp(i)));
            }
        }
    }

    /// Up and Down lead from his menu to the recommended and back.
    pub(super) fn ways(&mut self, [mid, y]: [i32; 2], lift: i32) {
        self.rounded([mid - 14, y - 34, 28, 68], [7.; 4], 0, 235, None);
        for (index, top) in [(160, y - 24 + lift), (161, y + 8 - lift)] {
            let b = [mid - 10, top, 20, 14];
            self.toned("status", 1, index, b, GREEN);
        }
    }

    /// A button of his menu. Like those of Camp it bobs while it is chosen.
    /// `u` is how large a pixel of the lower screen is.
    pub(super) fn mido_tile(&mut self, label: &str, [mid, floor]: [i32; 2], u: f32, on: bool) {
        let px = |v: f32| (v * u).round() as i32;
        let side = px(if on { 43.5 } else { 33. });
        let bob = if on {
            px((cards::dip(self.tick) - 1) as f32)
        } else {
            0
        };
        let top = floor - side + bob;
        let plate = [mid - side / 2, top, side, side];
        if on {
            let light = cards::beat(self.tick + self.clock);
            self.art
                .lit_sprite(&mut self.canvas, "commandmenu", 35, plate, light);
        } else {
            self.art
                .sprite(&mut self.canvas, "commandmenu", 0, 34, plate, 1.);
        }
        let size = px(22.35);
        let icon = [
            mid - size / 2,
            top + px(if on { 8. } else { 1.9 }),
            size,
            size,
        ];
        self.art.command(&mut self.canvas, label, false, icon, on);
        let [w, h] = if on { [46., 15.5] } else { [35., 11.7] }.map(px);
        let word = [mid - w / 2, floor - h - 2, w, h];
        self.art.caption(&mut self.canvas, label, false, word, on);
    }

    /// His page as it was, but for what moves on it by itself.
    pub(super) fn step_mido(&mut self, v: &Page) {
        let kind = Kind::mido(v);
        if !self.panel_turn.settled() {
            return;
        }
        let now = (cards::beat(self.tick + self.clock), cards::dip(self.tick));
        if kind == Kind::Lobby && now != self.beat {
            let [top, tall] = TILES.map(|v| v as u32);
            let [l, r] = [LEFT, LEFT + WIDE].map(|v| v as u32);
            self.clear_patch([l, top, r, top + tall]);
            self.hits.retain(|(_, h)| !matches!(h, Intent::Camp(_)));
            self.lobby_tiles(v, true);
            if v.transitioning() {
                self.hits.retain(|(_, h)| !matches!(h, Intent::Camp(_)));
            }
        }
        self.step_light();
    }

    // ---------------------------------------------------------- The search

    fn search(&mut self, v: &Page) {
        self.panel_title([SEARCH, 20, SPAN], "Conditions");
        self.possible([SEARCH + SPAN - 8, 27], v.limit);
        self.banded([SEARCH, 56, SPAN, END - 56]);
        let listed = v.parent.is_some();
        let (labels, row) = match &v.parent {
            Some((labels, row)) => (labels, *row),
            None => (&v.rows, v.row),
        };
        for (i, label) in labels.iter().enumerate() {
            let b = [SEARCH, FIELDS + FIELD * i as i32, SPAN, FIELD - 6];
            let value = v.values.get(i).map_or("", String::as_str);
            self.condition(label, value, b, i == row);
            if !listed {
                let hit = [SEARCH, b[1] - 2, SPAN, FIELD];
                self.hits.push((hit, Intent::Move(v.start + i)));
            }
        }
        if listed {
            self.choices(v, FIELDS + FIELD * row as i32);
        }
        let bar = [SEARCH + SPAN - 27, 60, 24, END - 64];
        let shown = v.rows.len().max(1);
        self.scroll_track(bar, v.start, shown, v.total.max(shown));
    }

    fn condition(&mut self, label: &str, value: &str, b @ [x, y, w, h]: Box2, on: bool) {
        let ink = if on { PAPER } else { 0 };
        // Those that show or hide others are round.
        if matches!(value, "+" | "-") {
            let pill = [x + 6, y, w - 12, h];
            let round = h as f32 / 2.;
            self.rounded([x + 8, y + 3, w - 12, h], [round; 4], LINE, 255, None);
            let fill = if on { 0 } else { WHITE };
            self.rounded(pill, [round; 4], fill, 255, None);
            let disc = [x + 14, y + 4, h - 8, h - 8];
            if value == "+" {
                self.toned("fusion", 0, 156, disc, 0xff4b3c);
            } else {
                self.toned("fusion", 0, 160, disc, GREEN);
            }
            self.iv_text([x, y + 3, w, 26], ink, label, 0.5);
            return;
        }
        if on {
            self.rect([x, y - 1, w, h + 3], 0, 255);
        } else {
            self.white_band(b);
        }
        let tick = [x + 14, y + 7, 18, 18];
        if on {
            self.toned("fusion", 0, 149, tick, GREEN);
        } else {
            self.art
                .sprite(&mut self.canvas, "fusion", 0, 144, tick, 1.);
        }
        let plain = matches!(value, "On" | "Off");
        let set = value == "On" || !plain && !value.is_empty() && value != "Don't specify";
        if set {
            self.toned("fusion", 0, 145, [x + 12, y + 1, 25, 25], 0xd8120e);
        }
        let [left, wide] = VALUE;
        let end = if plain { x + w - 34 } else { left - 6 };
        self.fitted([x + 42, y + 4, end - x - 42, 25], ink, label);
        if plain || value.is_empty() {
            return;
        }
        let arrow = [left + wide - 18, y + 2, 18, h - 4];
        let field = [left, y + 2, wide - 20, h - 4];
        self.rect(field, if on { WHITE } else { 0xa5a2a5 }, 255);
        let [x, y, w, h] = field;
        if !on {
            self.rect([x + 1, y + 1, w - 2, h - 2], 0x525152, 255);
        }
        let ink = if on { 0 } else { PAPER };
        self.fitted([x + 7, y + 2, w - 12, 25], ink, value);
        if on {
            self.toned("fusion", 0, 148, arrow, GREEN);
        } else {
            self.art
                .sprite(&mut self.canvas, "fusion", 0, 143, arrow, 1.);
        }
    }

    /// What a condition can be set to, in a list that unrolls from it.
    fn choices(&mut self, v: &Page, from: i32) {
        let [left, wide] = VALUE;
        let level = self.popups.menu.level(true, popup::Popups::UNFOLD) as f32;
        let part = (level / 9.).min(1.);
        let tall = FIELD * v.rows.len() as i32;
        let top = FIELDS - 2;
        // Its first row leaves from that of the condition.
        let way = |to: i32, from: i32| from + ((to - from) as f32 * part).round() as i32;
        let [open, close] = [way(top, from), way(top + tall, from + FIELD)];
        let clip = [left - 12, top - 8, wide + 16, tall + 16];
        let shown = move |y: f32| {
            let inside = y >= (open - 8) as f32 && y < (close + 8) as f32;
            f32::from(inside)
        };
        let whole = part == 1.;
        let paint = |ui: &mut Self| {
            let x = left - 6;
            let w = wide + 5;
            ui.rect([x - 3, top - 1, w + 6, tall + 4], LINE, 235);
            for on in [false, true] {
                for (i, label) in v.rows.iter().enumerate() {
                    if (i == v.row) != on {
                        continue;
                    }
                    let y = top + FIELD * i as i32;
                    let b = if on {
                        let b = [x - 5, y - 4, w + 8, FIELD + 8];
                        ui.rect(b, 0, 255);
                        let edge = [b[0], b[1] + b[3] - 6, b[2], 4];
                        ui.lit_edge(edge, shop::Glint::COLUMN);
                        ui.fitted([x + 2, y + 2, w - 10, 29], 0x109a10, label);
                        b
                    } else {
                        let b = [x, y, w, FIELD - 2];
                        ui.rect(b, WHITE, 255);
                        ui.fitted([x + 12, y + 5, w - 18, 25], 0, label);
                        b
                    };
                    if whole {
                        ui.hits.push((b, Intent::Move(v.start + i)));
                    }
                }
            }
        };
        if whole {
            paint(self);
        } else {
            self.popup(clip, 0., shown, paint);
            self.edge = None;
        }
    }

    // ------------------------------------------------------ What it found

    fn found(&mut self, v: &Page, lit: bool) {
        let sorting = v.tag == "fusion_sort";
        let [first, row] = if sorting { v.under } else { [v.start, v.row] };
        let start = self.hits.len();
        if v.horizontal {
            self.found_cards(v, first, Some(row).filter(|_| lit));
        } else {
            self.found_list(v, first, Some(row).filter(|_| lit && !sorting));
        }
        if sorting {
            self.hits.truncate(start);
            let labels: Vec<_> = v.rows.iter().map(String::as_str).collect();
            let mid = SEARCH + SPAN / 2;
            // All of the page is dark but for its help and its keys.
            let shade = [0, 0, 1280, END];
            self.sort_box(shade, [mid, 140, 250, 38], &labels, v.row, true);
        }
    }

    fn found_title(&mut self, v: &Page, y: i32) {
        self.panel_title([LEFT, y, WIDE], "Result");
        self.possible([LEFT + WIDE - 8, y + 7], v.limit);
    }

    fn found_list(&mut self, v: &Page, first: usize, row: Option<usize>) {
        self.found_title(v, 20);
        let x = SEARCH;
        let names = [(66, 40, "LV"), (110, 76, "Race"), (190, 60, "Name")];
        let names = names.map(|(at, w, name)| (x + at, w, name));
        self.columns([x, 56, SPAN, FOUND - 56], &names);
        self.glass([x, FOUND, SPAN, END - FOUND]);
        self.column_backs([x, FOUND, END - FOUND], [[66, 40], [108, 78]]);
        let right = x + SPAN - 30;
        self.rules([x + 8, FOUND, right - x - 8], STEP, 7);
        for on in [false, true] {
            for (i, d) in v.results.iter().enumerate() {
                if (Some(i) == row) != on {
                    continue;
                }
                let y = FOUND + STEP * i as i32;
                let b = if on {
                    let b = [x + 2, y - 5, right - x - 2, STEP + 11];
                    self.raised_row(b, shop::Glint::LIST);
                    b
                } else {
                    [x, y, right - x, STEP]
                };
                let mid = y + STEP / 2 - if on { 2 } else { 1 };
                let eye = [x + if on { 4 } else { 10 }, mid - 14, 56, 28];
                self.fusion_eye(d, eye);
                self.demon_line(d, [x, mid], [68, 110, 190, SPAN - 92], v.limit, on);
                if v.unregistered[i] {
                    self.new_flag([right - 58, mid - 10, 56]);
                }
                self.hits.push((b, Intent::Move(first + i)));
            }
        }
        let bar = [x + SPAN - 27, FOUND + 4, 24, END - FOUND - 8];
        self.scroll_track(bar, first, 8, v.total);
    }

    /// The dark and the orange column a list has, behind its rows.
    pub(super) fn column_backs(&mut self, [x, y, h]: [i32; 3], [level, race]: [[i32; 2]; 2]) {
        self.rect([x + level[0], y, level[1], h], 0x4a494a, 224);
        self.rect([x + race[0], y, race[1], h], 0xefae4f, 224);
    }

    /// Level, race and name in such columns. The raised row is black across.
    pub(super) fn demon_line(
        &mut self,
        d: &Demon,
        [x, mid]: [i32; 2],
        [level, race, name, end]: [i32; 4],
        limit: u8,
        on: bool,
    ) {
        let h = if on { 28 } else { 24 };
        let top = mid - h / 2;
        let high = d.level > limit;
        let tone = if high { TOO_HIGH } else { PAPER };
        let figures = [x + level, mid - 12, race - level - 9, 24];
        self.iv_number(figures, tone, &d.level.to_string(), 1.);
        let tone = if on { PAPER } else { 0x7b4a00 };
        self.fitted([x + race + 2, top, name - race - 10, h], tone, &d.race);
        let tone = match (high || d.stock, on) {
            (true, true) => 0x8c8a8c,
            (true, false) => OUT,
            (_, true) => PAPER,
            _ => 0,
        };
        self.fitted([x + name, top, end - name, h], tone, &d.name);
    }

    fn found_cards(&mut self, v: &Page, first: usize, row: Option<usize>) {
        self.found_title(v, CARDS - 46);
        self.rect([LEFT, CARDS - 10, WIDE, 4], ORANGE, 255);
        for on in [false, true] {
            for (i, d) in v.results.iter().enumerate() {
                if (Some(i) == row) == on {
                    let b = card_of(v.results.len(), i);
                    self.found_card(d, b, v, [on, v.unregistered[i]]);
                    self.hits.push((b, Intent::Camp(first + i)));
                }
            }
        }
        // How far along they are, where the lower screen has it.
        let strip = [LEFT, END - 28, WIDE, 28];
        self.rect(strip, 0xf4f2f4, 236);
        let mid = strip[1] + 14;
        let last = v.total.saturating_sub(4);
        for (index, at, can) in [
            (234, LEFT + 10, first > 0),
            (233, LEFT + WIDE - 24, first < last),
        ] {
            let alpha = if can { 1. } else { 0.45 };
            let b = [at, mid - 10, 14, 20];
            self.art
                .sprite(&mut self.canvas, "fusion", 0, index, b, alpha);
        }
        let [from, room] = [LEFT + 32, WIDE - 64];
        self.rect([from, mid - 4, room, 8], 0, 255);
        let long = room * 4 / v.total.max(4) as i32;
        let along = (room - long) * first.min(last) as i32 / last.max(1) as i32;
        self.rect([from + along + 2, mid - 2, long - 4, 4], PAPER, 255);
    }

    fn found_card(&mut self, d: &Demon, b @ [x, y, w, h]: Box2, v: &Page, [on, new]: [bool; 2]) {
        let hidden = d.name == "???";
        let high = d.level > v.limit;
        self.rect(b, if on { PAPER } else { 0 }, 255);
        let inside = [x + 2, y + 2, w - 4, h - 4];
        self.silver_paper(inside);
        let opacity = if hidden { 0.43 } else { 1. };
        self.art
            .fusion_portrait(&mut self.canvas, d.id, inside, opacity, hidden);
        if high && !hidden {
            // In its own shadow.
            self.art
                .fusion_portrait(&mut self.canvas, d.id, inside, 0.42, true);
        }
        if hidden {
            self.iv_text([x, y + h / 2 - 15, w, 30], 0, "???", 0.5);
        }
        self.rect([x + 2, y + 2, w - 4, 22], 0, 226);
        let tone = if high || d.stock { 0x8c8a8c } else { PAPER };
        let name = [x + 4, y + 3, w - 8, 21];
        if self.name_width(&d.name, 21).unwrap_or(0) > name[2] {
            self.iv_narrow(name, tone, &d.name);
        } else {
            self.iv_text(name, tone, &d.name, 0.5);
        }
        let foot = y + h - 24;
        self.rect([x + 2, foot, w - 4, 22], 0x1c1a1c, 214);
        self.bold([x + 5, foot + 3, 21, 17], 0xb5b2b5, "Lv.", 0.);
        let tone = if high { TOO_HIGH } else { PAPER };
        let level = [x + 25, foot + 1, 24, 21];
        self.iv_number(level, tone, &d.level.to_string(), 0.5);
        let race = [x + 52, foot + 2, w - 57, 19];
        if self.name_width(&d.race, 19).unwrap_or(0) > race[2] {
            self.iv_narrow(race, PAPER, &d.race);
        } else {
            self.iv_text(race, PAPER, &d.race, 1.);
        }
        if new {
            self.new_flag([x - 3, foot - 19, 50]);
        }
        if on {
            // Its glow, in the three pieces the game has it in.
            let u = w as f32 / 78.;
            let px = |v: f32| (v * u).round() as i32;
            let [l, wide, end] = [x - px(5.5), px(89.), px(16.)];
            let top = y - px(5.5);
            let low = y + h + px(5.5) - end;
            for (index, b) in [
                (226, [l, top + end, wide, low - top - end]),
                (225, [l, top, wide, end]),
                (224, [l, low, wide, end]),
            ] {
                self.art.sprite(&mut self.canvas, "fusion", 0, index, b, 1.);
            }
        }
    }
}
