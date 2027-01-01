use super::*;
use crate::mido::{Demon, Page};

impl Page {
    pub(super) fn sheet(&self) -> bool {
        matches!(
            self.tag,
            "fusion_pledge"
                | "fusion_recommended"
                | "fusion_pairs"
                | "fusion_notice"
                | "fusion_special"
                | "fusion_special_notice"
                | "fusion_inherit"
                | "fusion_skill_notice"
                | "fusion_confirm"
        ) || (self.tag == "fusion_sort" && !self.pairs.is_empty())
    }
}

/// Ticks since all the demons of a fusion are scanned.
#[derive(Default)]
pub(super) struct Scanned(u8);

impl Scanned {
    /// The last one can be seen for a moment.
    const STAYS: u8 = 30;
    const GOES: u8 = 14;

    /// Whether something moves.
    pub(super) fn sample(&mut self, view: &View) -> bool {
        let was = self.gone();
        self.0 = match view {
            View::Scan(v) if v.display.complete(v.parents.len()) => {
                (self.0 + 1).min(Self::STAYS + Self::GOES)
            }
            _ => 0,
        };
        self.gone() != was
    }

    fn gone(&self) -> f32 {
        f32::from(self.0.saturating_sub(Self::STAYS)) / f32::from(Self::GOES)
    }
}

/// A list of fusions on its way out, along with the stats above it.
#[derive(Default)]
pub(super) struct ClosingList {
    /// The recommended ones, which the game goes without at once.
    page: Option<Page>,
    /// The one a fusion was agreed to on, which leaves in one piece.
    last: Option<Page>,
    since: Option<u64>,
}

impl ClosingList {
    /// Ticks until those are gone.
    const GONE: u64 = 8;

    /// Pass every tick. True while there is a step to repaint.
    pub(super) fn sample(&mut self, view: &View, tick: u64) -> bool {
        let was = self.since.is_some();
        match view {
            View::Mido(v)
                if v.phase == 33 && !v.onward && v.tag != "fusion_confirm" && v.sheet() =>
            {
                self.page = None;
                self.since.get_or_insert(tick);
            }
            View::Mido(v) if v.tag == "fusion_confirm" => {
                *self = Self {
                    last: Some(v.clone()),
                    ..Self::default()
                };
            }
            View::Mido(v) if v.tag == "fusion_recommended" => {
                (self.since, self.last) = (None, None);
                if !v.keys.is_empty() && self.page.as_ref() != Some(v) {
                    self.page = Some(v.clone());
                }
            }
            View::Mido(v) if v.lobby().is_some() && self.page.is_some() => {
                if tick >= *self.since.get_or_insert(tick) + Self::GONE {
                    *self = Self::default();
                }
            }
            _ => *self = Self::default(),
        }
        was || self.since.is_some()
    }

    /// How far it is to the left, and the page if the game has none.
    fn at(&self, tick: u64) -> Option<(usize, Option<&Page>)> {
        let age = tick.saturating_sub(self.since?).min(200) as u8;
        // These do not wait.
        let waited = if self.page.is_some() { 3 } else { 0 };
        let offset = status::left(age + waited).min(520);
        Some((offset, self.page.as_ref()))
    }
}

impl Ui {
    pub(super) fn mido_header(&mut self, x: i32, y: i32, w: i32, title: &str, tail: &str) {
        self.rect([x, y, w, 36], 0x040507, 255);
        self.rect([x, y + 34, w, 2], 0xffa800, 255);
        let extra = if tail.is_empty() {
            0
        } else {
            (tail.chars().count() as i32 * 14 + 20).min(w / 2)
        };
        self.align([x + 5, y, w - extra - 10, 34], GOLD, 29., title, 0.);
        if extra > 0 {
            self.align([x + w - extra - 4, y, extra, 34], PAPER, 24., tail, 1.);
        }
    }
    pub(super) fn mido_row(&mut self, b: Box2, on: bool) {
        let [x, y, w, h] = b;
        self.rect(b, if on { 0x030406 } else { 0xe9e8eb }, 255);
        if on {
            self.rect([x, y, 4, h], LIME, 255);
        } else {
            self.art
                .sprite(&mut self.canvas, "partypanel", 2, 0, b, 0.15);
            self.rect([x, y + h - 1, w, 1], 0x767578, 255);
        }
    }
}

/// How high what Mido says leaves a sheet.
const SAID: i32 = 462;
/// A pair, and the first one.
const PAIR: i32 = 54;
const PAIRS: i32 = 273;

impl Ui {
    /// The bar over a sheet with its name, and the demon it is about.
    pub(super) fn fusion_head(&mut self, title: &str, of: Option<(&Demon, u8)>, arrow: bool) {
        self.sheet_page();
        self.sheet_head();
        self.bold([12, 220, 180, 24], fusion::ORANGE, title, 0.);
        let Some((d, limit)) = of else { return };
        if arrow {
            self.art
                .sprite(&mut self.canvas, "fusion", 0, 235, [190, 221, 11, 20], 1.);
            self.rect([203, 243, 292, 4], fusion::GREEN, 255);
        }
        let y = 219;
        self.bold([212, y + 2, 28, 21], fusion::ORANGE, "Lv.", 0.);
        let high = d.level > limit;
        let tone = if high { fusion::TOO_HIGH } else { PAPER };
        self.iv_number([238, y, 32, 24], tone, &d.level.to_string(), 1.);
        self.fitted([280, y + 1, 92, 23], fusion::ORANGE, &d.race);
        let tone = if high || d.stock { 0x8c8a8c } else { PAPER };
        self.fitted([380, y + 1, 134, 23], tone, &d.name);
    }

    /// Who is fused: the name, and below it level, race and eyes.
    fn ingredient(&mut self, d: &Demon, [x, y]: [i32; 2], on: bool) {
        let ink = if on { PAPER } else { 0 };
        self.fitted([x + 10, y + 1, 168, 24], ink, &d.name);
        let plate = [x + 2, y + 26, 54, 24];
        self.rounded(plate, [3.; 4], 0x424142, 255, None);
        self.bold([x + 7, y + 29, 24, 19], fusion::ORANGE, "Lv.", 0.);
        let level = [x + 26, y + 26, 27, 24];
        self.iv_number(level, PAPER, &d.level.to_string(), 1.);
        let tone = if on { fusion::ORANGE } else { 0x7b4a00 };
        self.fitted([x + 61, y + 27, 65, 23], tone, &d.race);
        self.ingredient_eye(d, [x + 128, y + 25, 52, 26]);
    }

    fn combinations(&mut self, v: &Page, lit: bool) {
        let notice = v.tag == "fusion_notice";
        let sorting = v.tag == "fusion_sort";
        let [window, row] = if sorting { v.under } else { [v.window, v.row] };
        self.fusion_head("Combination", v.results.first().map(|d| (d, v.limit)), true);
        let names = [(0, 188, "1st"), (188, 188, "2nd"), (376, 114, "Cost")];
        self.columns([0, 247, 520, 24], &names);
        let (count, end) = if notice { (3, SAID) } else { (6, glass::FOOT) };
        let first = window.min(row).max((row + 1).saturating_sub(count));
        if v.pairs.len() > count {
            self.scroll_track([495, 278, 23, end - 286], first, count, v.pairs.len());
        }
        for on in [false, true] {
            for (i, pair) in v.pairs.iter().enumerate().skip(first).take(count) {
                if (lit && i == row && !sorting) != on {
                    continue;
                }
                let y = PAIRS + PAIR * (i - first) as i32;
                let b = if on {
                    let b = [6, y - 3, 486, PAIR + 9];
                    self.raised_row(b, shop::Glint::LIST);
                    b
                } else {
                    let b = [0, y, 490, PAIR];
                    self.row_plate(b);
                    self.rect([0, y + 1, 489, 24], 0x525052, 46);
                    self.rect([188, y + 1, 188, PAIR - 5], 0, 26);
                    b
                };
                self.ingredient(&pair[0], [8, y], on);
                self.ingredient(&pair[1], [194, y], on);
                let cost = [382, y + 14, 102, 26];
                let ink = if on { PAPER } else { 0 };
                match v.charges[i] {
                    Some(price) => {
                        let dear = price > v.money;
                        let ink = if dear { fusion::TOO_HIGH } else { ink };
                        self.iv_number(cost, ink, &price.to_string(), 1.);
                    }
                    None => self.iv_name(cost, ink, "Book", 1.),
                }
                if !notice && !sorting {
                    self.hits.push((b, Intent::Move(i)));
                }
            }
        }
        if sorting {
            let labels: Vec<_> = v.rows.iter().map(String::as_str).collect();
            self.sheet_sort(&labels, v.row);
        }
    }

    fn special_components(&mut self, v: &Page) {
        let notice = v.tag == "fusion_special_notice";
        self.fusion_head("Special", v.results.first().map(|d| (d, v.limit)), true);
        let names = [(0, 376, "Components"), (376, 114, "Cost")];
        self.columns([0, 247, 520, 24], &names);
        let rows = v.components.len().div_ceil(2).max(1) as i32;
        let area = [6, PAIRS, 486, rows * PAIR + 10];
        self.raised_row(area, shop::Glint::LIST);
        self.rect([190, PAIRS, 186, rows * PAIR], PAPER, 32);
        for i in 1..rows {
            self.rect([6, PAIRS + PAIR * i, 370, 2], 0x4a494a, 255);
        }
        for (i, d) in v.components.iter().enumerate() {
            let at = [[8, 194][i % 2], PAIRS + 2 + PAIR * (i / 2) as i32];
            self.ingredient(d, at, true);
        }
        if let Some(&Some(price)) = v.charges.first() {
            let dear = price > v.money;
            let ink = if dear { fusion::TOO_HIGH } else { PAPER };
            let cost = [382, PAIRS + rows * PAIR / 2 - 13, 102, 26];
            self.iv_number(cost, ink, &price.to_string(), 1.);
        }
        if !notice && v.keys.iter().any(|k| k.0 == Pad::A && k.1 == "OK") {
            self.hits.push((area, Intent::Move(0)));
        }
    }

    pub(super) fn inherit_skill(
        &mut self,
        e: &crate::battle::Entry,
        b: Box2,
        focus: bool,
        staged: bool,
    ) {
        let [x, y, w, h] = b;
        let mid = y + h / 2 - if focus { 3 } else { 0 };
        if focus {
            self.raised_row(b, shop::Glint::COLUMN);
        }
        let size = if focus { 30 } else { 25 };
        if let Some(key) = e.icon {
            self.tile(key, [x + 5, mid, size], focus);
        }
        self.skill_rank(x + 36, mid, e.rank);
        let colour = match (staged, focus) {
            (true, _) => 0x168400,
            (false, true) => PAPER,
            _ => 0,
        };
        let left = x + size + 9;
        let tall = if focus { 27 } else { 24 };
        let room = x + w - 64 - left;
        self.fitted([left, mid - tall / 2, room, tall], colour, &e.name);
        if let Some(cost) = e.detail.strip_suffix(" MP") {
            self.close_cost([x + w - 6, mid], [2., glass::PLATE], cost, focus);
        }
    }

    /// Which skills to hand down. Once Mido speaks there is less room.
    fn inheritance(&mut self, v: &Page, lit: bool) {
        let notice = v.tag == "fusion_skill_notice";
        let of = v.results.first();
        self.fusion_head("Select Skill", of.map(|d| (d, 255)), false);
        let (visible, step) = if notice { (6, 31) } else { (8, 32) };
        let first = v.window.min(v.row).max((v.row + 1).saturating_sub(visible));
        let top = 275;
        let tall = step * visible as i32;
        self.rect([244, 247, 26, 28], 0, 255);
        self.rect([0, 247, 244, 28], fusion::ORANGE, 255);
        self.rect([270, 247, 250, 28], fusion::ORANGE, 255);
        self.iv_text([0, 249, 188, 25], 0, "Inheriting", 0.5);
        self.iv_text([270, 249, 250, 25], 0, "Parent Skills", 0.5);
        if let Some(d) = of {
            self.art.eye(&mut self.canvas, d.id, [190, 248, 52, 26], 1.);
        }
        self.pointing_dots([257, 261]);
        let lit = !self.heirs(v, [top, step], visible) && lit;
        // The rest of the list is there, too.
        for i in v.candidates.len().saturating_sub(first)..visible {
            self.row_plate([268, top + step * i as i32, 228, step + 1]);
        }
        let taken = |e: &crate::battle::Entry| v.staged.iter().any(|s| s.id == e.id);
        for on in [false, true] {
            for (i, e) in v.candidates.iter().enumerate().skip(first).take(visible) {
                if (lit && i == v.row) != on {
                    continue;
                }
                let y = top + step * (i - first) as i32;
                let b = if on {
                    [256, y - 5, 240, step + 11]
                } else {
                    self.row_plate([268, y, 228, step + 1]);
                    [268, y, 228, step - 2]
                };
                self.inherit_skill(e, b, on, taken(e));
                if !notice {
                    self.hits.push((b, Intent::Move(i)));
                }
            }
        }
        let total = v.candidates.len();
        self.scroll_track([498, top + 3, 21, tall - 8], first, visible, total);
        if notice {
            return;
        }
        // Up to four fit below the first list.
        let band = top + tall + 1;
        let wide = if v.upcoming.len() > 4 { 520 } else { 244 };
        self.rect([0, band, wide, 23], fusion::ORANGE, 255);
        self.bold([10, band + 1, wide - 16, 21], 0, "Learnable Skills", 0.);
        self.lessons(&v.upcoming, [band + 26, 40]);
    }

    /// What it learns later on, of which only the kind is known.
    fn lessons(&mut self, icons: &[u16], [y, h]: [i32; 2]) {
        for (i, &icon) in icons.iter().enumerate() {
            let x = 10 + i as i32 * 60;
            self.rect([x + 2, y + 2, 56, h - 2], 0x313031, 200);
            self.rect([x, y, 56, h - 2], 0xf4f2f4, 255);
            let b = [x + 4, y + h / 2 - 14, 26, 26];
            self.art.sprite(&mut self.canvas, "icon", 1, icon, b, 1.);
            self.iv_text([x + 31, y + h / 2 - 15, 22, 29], 0, "?", 0.5);
        }
    }

    fn skills_head(&mut self) {
        self.sheet_page();
        self.sheet_head();
        self.iv_title([0, 221, 520, 22], 0xffa000, "SKILLS");
    }

    /// A plate for each skill, and for those there is room for.
    fn skill_plates(&mut self, v: &Page, [top, step, count]: [i32; 3]) {
        for i in 0..count {
            let b = [0, top + step * i, 510, step];
            match i as usize {
                i if i < v.staged.len() => self.row_plate(b),
                i => self.bare_plate(b, i >= v.capacity),
            }
        }
    }

    /// The skills of the demon to be, before it is made.
    fn confirmation(&mut self, v: &Page, lit: bool) {
        self.skills_head();
        let (top, step, count) = (249, 35, 8);
        self.skill_plates(v, [top, step, count]);
        for on in [false, true] {
            for (i, e) in v.staged.iter().enumerate() {
                if (lit && i == v.row) != on {
                    continue;
                }
                let y = top + step * i as i32;
                let b = if on {
                    [7, y - 4, 503, step + 8]
                } else {
                    [14, y, 496, step]
                };
                if on {
                    self.lit_bar(b);
                }
                let tone = match (v.inherited.get(i) == Some(&true), on) {
                    (true, true) => 0x6eff00,
                    (true, false) => 0x168400,
                    (_, true) => PAPER,
                    _ => 0,
                };
                self.sheet_row(e, b, on, tone);
                self.hits.push((b, Intent::Move(i)));
            }
        }
        let band = glass::FOOT - 64;
        self.rect([0, band, 520, 26], 0xffa400, 255);
        self.iv_title([0, band + 2, 520, 22], 0, "Learnable Skills");
        self.lessons(&v.upcoming, [band + 27, 36]);
    }

    /// The demons that are fused, until the last of them is scanned. Then they
    /// go over the side of the screen.
    pub(super) fn scan(&mut self, v: &crate::mido::Scan) {
        let gone = self.scanned.gone();
        let area = [900, 0, 380, 420];
        // On a wider screen it would be cut off where the overlay ends.
        let (right, shown) = match gone {
            _ if self.viewport[0] > 1280 => (0., 1. - gone),
            _ => (gone * gone * 500., 1.),
        };
        if gone == 0. || v.display.done {
            self.scan_cards(v);
        } else if gone < 1. {
            self.popup(area, right, |_| shown, |ui| ui.scan_cards(v));
        }
        self.scan_keys(v);
    }

    fn scan_keys(&mut self, v: &crate::mido::Scan) {
        if v.display.fade == 255 {
            return;
        }
        let first_key = self.hits.len();
        self.actions_at(&v.keys, 1252, 660);
        // The live Skip key enters on the lower image along with the cards.
        for i in first_key..self.hits.len() {
            self.rect(self.hits[i].0, 0, v.display.fade);
        }
    }

    fn scan_cards(&mut self, v: &crate::mido::Scan) {
        // Keep the central cylinder, Mido and the lower dialogue unobstructed.
        use crate::mido::Stamp;
        let display = v.display;
        if display.fade == 255 {
            return;
        }
        if display.done {
            // The new demon fills the screen and speaks while this phase persists.
            self.rect([1038, 14, 220, 44], 0, 225);
            self.art
                .sprite(&mut self.canvas, "fusion", 0, 542, [1048, 20, 200, 32], 1.);
            return;
        }
        let y = 68;
        let w = v.parents.len() as i32 * 158;
        let x = 1258 - w;
        self.rect([x, y, w, 298], 0, 242);
        self.art.sprite(
            &mut self.canvas,
            "fusion",
            0,
            518,
            [x + 8, y + 5, 240, 20],
            1.,
        );
        for (i, d) in v.parents.iter().enumerate() {
            let l = x + 158 * i as i32 + 2;
            let on = display.current == Some(i);
            let frame = if on {
                0x7edb1f
            } else if display.error() {
                0xfa4d56
            } else {
                0x626262
            };
            self.rect([l, y + 30, 154, 196], frame, 255);
            let area = [l + 3, y + 33, 148, 190];
            self.silver_paper(area);
            if display.error() {
                self.rect(area, 0xff676e, 96);
            }
            match display.cards[i] {
                Stamp::Portrait => {
                    self.art
                        .fusion_portrait(&mut self.canvas, d.id, area, 1., false);
                }
                stamp @ (Stamp::Error(a) | Stamp::Scanned(a)) => {
                    let error = matches!(stamp, Stamp::Error(_));
                    let opacity = f32::from(a) / 8.;
                    self.rect([l + 5, y + 106, 144, 36], 0, 31 * a);
                    self.rect(
                        [l + 8, y + 109, 138, 30],
                        if error { 0xe01216 } else { 0x676767 },
                        31 * a,
                    );
                    let arrow = if error { 497 } else { 494 };
                    for (index, rect) in [
                        (arrow, [l + 62, y + 86, 30, 21]),
                        (if error { 522 } else { 521 }, [l + 8, y + 110, 138, 28]),
                        (arrow + 1, [l + 62, y + 141, 30, 21]),
                    ] {
                        self.art
                            .sprite(&mut self.canvas, "fusion", 0, index, rect, opacity);
                    }
                }
            }
            self.rect([l + 3, y + 33, 148, 26], 0, 217);
            self.iv_name(
                [l + 6, y + 35, 142, 22],
                if on { LIME } else { PAPER },
                &d.name,
                0.5,
            );
            self.rect([l + 3, y + 197, 148, 26], 0, 211);
            self.iv_name([l + 6, y + 199, 29, 20], 0xffaa00, "Lv.", 0.);
            self.iv_number([l + 36, y + 198, 30, 22], PAPER, &d.level.to_string(), 0.);
            self.iv_name([l + 66, y + 199, 81, 20], PAPER, &d.race, 1.);
            self.rect(
                [l + 2, y + 228, 150, 28],
                if on {
                    0x7edb1f
                } else if display.error() {
                    0xffc7c7
                } else {
                    0xcecece
                },
                255,
            );
            if on {
                self.art.sprite(
                    &mut self.canvas,
                    "fusion",
                    0,
                    537,
                    [l + 61, y + 217, 32, 18],
                    1.,
                );
            }
            self.art.sprite(
                &mut self.canvas,
                "fusion",
                0,
                (if on { 533 } else { 528 }) + i as u16,
                [l + 40, y + 231, 74, 22],
                1.,
            );
        }
        if display.error() {
            self.art.sprite(
                &mut self.canvas,
                "fusion",
                0,
                543,
                [x + (w - 220) / 2, y + 261, 220, 32],
                1.,
            );
        } else {
            self.art.sprite(
                &mut self.canvas,
                "fusion",
                0,
                541,
                [x + (w - 200) / 2, y + 261, 200, 32],
                1.,
            );
            self.art.sprite(
                &mut self.canvas,
                "fusion",
                0,
                524,
                [x + w - 50, y + 268, 18, 18],
                1.,
            );
        }
        if display.fade != 0 {
            self.rect([x, y, w, 298], 0, display.fade);
        }
    }
    fn fusion_pledge(&mut self, v: &Page) {
        if v.pledge_fade == 255 {
            return;
        }
        self.skills_head();
        let count = v.staged.len().clamp(1, 8) as i32;
        let step = (214 / count).min(35);
        // Before it is known how many it can have, there are none.
        if v.capacity > 0 {
            self.skill_plates(v, [248, step, 214 / step]);
        }
        for on in [false, true] {
            for (i, e) in v.staged.iter().take(8).enumerate() {
                if (i == v.row) != on {
                    continue;
                }
                let y = 248 + i as i32 * step;
                let b = if on {
                    [7, y - 3, 503, step + 7]
                } else {
                    [14, y, 496, step]
                };
                if on {
                    self.lit_bar(b);
                }
                let tone = match (v.inherited[i], on) {
                    (true, true) => 0x6eff00,
                    (true, false) => 0x168400,
                    (_, true) => PAPER,
                    _ => 0,
                };
                self.sheet_row(e, b, on, tone);
            }
        }
        if v.pledge_fade == 0 {
            self.actions_at(&v.keys, 515, SAID + 3);
        } else {
            self.darken([0, 216, 520, SAID - 216], v.pledge_fade);
        }
    }

    /// One of the recommended, to look at. The menu is below them as on the
    /// lower screen.
    fn recommended_sheet(&mut self, v: &Page) {
        const STEP: i32 = 66;
        self.fusion_head("Recommended", None, false);
        self.possible([510, 221], v.limit);
        let names = [
            (14, 64, "1st"),
            (102, 64, "2nd"),
            (190, 64, "Result"),
            (258, 34, "LV"),
            (296, 76, "Race"),
            (376, 64, "Name"),
        ];
        self.columns([0, 247, 520, 24], &names);
        for on in [false, true] {
            for (i, (pair, d)) in v.pairs.iter().zip(&v.results).take(3).enumerate() {
                if (i == v.row) != on {
                    continue;
                }
                let y = 273 + STEP * i as i32;
                let mid = y + 41;
                let shift = if on { 8 } else { 0 };
                let b = if on {
                    let b = [6, y + 9, 508, 66];
                    self.raised_row(b, shop::Glint::LIST);
                    b
                } else {
                    self.row_plate([0, y + 20, 510, 44]);
                    [0, y, 520, STEP]
                };
                self.recipe([14 - shift, mid, 32], pair, d, on);
                let tall = if on { 29 } else { 25 };
                let high = d.level > v.limit;
                let ink = if on { PAPER } else { 0 };
                let tone = if high { fusion::TOO_HIGH } else { ink };
                let level = [252, mid - 13, 38, 26];
                self.iv_number(level, tone, &d.level.to_string(), 1.);
                let race = if on { PAPER } else { 0x7b4a00 };
                let at = mid - tall / 2;
                self.fitted([300, at, 72, tall], race, &d.race);
                let tone = if high { fusion::OUT } else { ink };
                self.fitted([380, at, 128, tall], tone, &d.name);
                if v.unregistered.get(i) == Some(&true) {
                    self.new_flag([370 - shift, if on { y + 2 } else { y - 1 }, 64]);
                }
                self.hits.push((b, Intent::Move(i)));
            }
        }
        let left = 84 + 44 * (4 - v.menu.len() as i32);
        for (i, label) in v.menu.iter().enumerate() {
            let x = left + 88 * i as i32;
            self.mido_tile(label, [x + 44, glass::FOOT - 8], 2.6, false);
            let b = [x, glass::FOOT - 96, 88, 90];
            self.hits.push((b, Intent::Camp(i)));
        }
        self.ways([left - 28, glass::FOOT - 50], 0);
    }

    pub(super) fn stock_mark(&mut self, [x, y, _, h]: Box2) {
        let r = (h / 4).clamp(6, 9);
        self.art.sprite(
            &mut self.canvas,
            "fusion",
            0,
            91,
            [x - r, y - r, r * 2, r * 2],
            1.,
        );
    }
    fn ingredient_eye(&mut self, d: &Demon, rect: Box2) {
        self.fusion_eye(d, rect);
        if !d.stock && d.name != "???" {
            let [x, y, w, h] = rect;
            let r = (h / 4).clamp(6, 9);
            self.art.sprite(
                &mut self.canvas,
                "fusion",
                0,
                90,
                [x + w - 2 * r, y + h - 2 * r, r * 2, r * 2],
                1.,
            );
        }
    }

    pub(super) fn mido(&mut self, v: &Page) {
        if self.tabs.changing() && self.turn_tabs(&View::Mido(v.clone())) {
            return;
        }
        match self.closing_list.at(self.tick) {
            Some((offset, None)) => {
                let last = self.closing_list.last.clone();
                self.mido_page(last.as_ref().unwrap_or(v));
                return self.slide_sheet(offset);
            }
            Some((offset, Some(page))) if offset < 520 => {
                let page = page.clone();
                let (foot, bare) = (self.foot, self.bare);
                let all = [0, 216, 520, 504];
                self.popup(all, -(offset as f32), |_| 1., |ui| ui.mido_page(&page));
                (self.foot, self.bare) = (foot, bare);
                self.edge = None;
                self.hits.clear();
            }
            _ => (),
        }
        match popup::Kind::mido(v) {
            popup::Kind::Other => self.mido_page(v),
            _ => self.mido_panel(v),
        }
    }

    /// One of the sheets beside a portrait, down to its box of help. The
    /// cursor can be off it. False if it is none.
    pub(super) fn mido_sheet(&mut self, v: &Page, lit: bool) -> bool {
        match v.tag {
            "fusion_recommended" => self.recommended_sheet(v),
            "fusion_special" | "fusion_special_notice" => self.special_components(v),
            "fusion_pairs" | "fusion_notice" | "fusion_open" => self.combinations(v, lit),
            "fusion_sort" if !v.pairs.is_empty() => self.combinations(v, lit),
            "fusion_inherit" | "fusion_skill_notice" => self.inheritance(v, lit),
            "fusion_confirm" => self.confirmation(v, lit),
            _ => return false,
        }
        true
    }

    fn mido_page(&mut self, v: &Page) {
        let start = self.hits.len();
        let notice = matches!(v.tag, "fusion_notice" | "fusion_special_notice");
        match v.tag {
            "fusion_confirm" if v.agreed.is_some() => {
                self.status(v.agreed.as_ref().unwrap());
            }
            "fusion_pledge" => return self.fusion_pledge(v),
            "fusion_skill_notice" => {
                self.mido_sheet(v, true);
                self.actions_at(&v.keys, 515, SAID + 5);
                return;
            }
            _ if self.mido_sheet(v, true) => {
                if !notice {
                    self.fusion_foot(&v.help, &v.keys);
                }
            }
            _ => {
                self.mido_body(v, true);
                self.mido_foot(v, &v.help, &v.keys);
            }
        }
        if v.tag == "fusion_open" {
            self.hits.truncate(start);
            return;
        }
        if notice {
            self.actions_at(&v.keys, 515, SAID + 5);
            self.hits.truncate(start);
            return;
        }
        if v.transitioning() {
            self.hits.truncate(start);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Controls;
    use zakuro_core::services::hid::InputState;

    fn sample() -> Demon {
        Demon {
            stock: false,
            fallen: false,
            id: 1,
            level: 11,
            name: "???".into(),
            race: "Megami".into(),
        }
    }

    #[test]
    fn a_list_of_fusions_leaves_with_the_stats_above_it() {
        let step = |ui: &mut Ui, page: &Page, tick| {
            let view = View::Mido(page.clone());
            let changed = ui.closing_list.sample(&view, tick);
            ui.animation[0] |= changed;
            ui.update(&view, tick, None);
        };
        // What is on the left, below the stats.
        let ink = |ui: &Ui| {
            let wide = ui.canvas.width() as usize * 4;
            let rows = ui.layer().data().chunks_exact(wide).skip(220).take(300);
            rows.flat_map(|row| row[..4 * 520].chunks_exact(4))
                .filter(|p| p[3] != 0)
                .count()
        };
        let list = |tag| Page {
            tag,
            limit: 20,
            results: vec![sample()],
            pairs: vec![[sample(), sample()]],
            components: vec![sample(); 2],
            charges: vec![Some(0)],
            keys: vec![Action(Pad::B, "Back")],
            ..Default::default()
        };
        for tag in ["fusion_pairs", "fusion_special", "fusion_recommended"] {
            let mut ui = Ui::new(None, 16. / 9.).unwrap();
            let mut page = list(tag);
            step(&mut ui, &page, 1);
            let whole = ink(&ui);
            assert!(whole > 0);
            page.phase = 33;
            if tag == "fusion_recommended" {
                page = Page {
                    tag: "mido",
                    rows: vec!["Fusion".into()],
                    ..Default::default()
                };
            }
            let mut last = whole;
            for tick in 2..14 {
                step(&mut ui, &page, tick);
                let now = ink(&ui);
                assert!(now <= last, "{tag} {tick}");
                last = now;
            }
            assert_eq!(last, 0, "{tag}");
        }
    }

    #[test]
    fn the_page_a_fusion_is_agreed_to_on_leaves_in_one_piece() {
        use crate::status::{Content, Status};
        let step = |ui: &mut Ui, view: &View, tick| {
            let changed = ui.closing_list.sample(view, tick);
            ui.animation[0] |= changed;
            ui.update(view, tick, None);
            ui.layer().data().to_vec()
        };
        let keys = vec![Action(Pad::B, "Back"), Action(Pad::A, "Fusion")];
        let profile = Status {
            tag: "status_profile",
            name: "Hamsa".into(),
            keys: keys.clone(),
            help: Default::default(),
            row: 0,
            content: Content::Profile {
                alignment: "LAW",
                lines: vec!["The sacred white goose.".into()],
                total: 1,
            },
            turn: None,
        };
        for agreed in [None, Some(Box::new(profile.clone()))] {
            let mut ui = Ui::new(None, 16. / 9.).unwrap();
            let mut page = Page {
                tag: "fusion_confirm",
                phase: 19,
                capacity: 4,
                help: ["Weak Elec attack".into(), String::new()],
                keys: keys.clone(),
                ..Page::default()
            };
            let open = match &agreed {
                Some(v) => View::Status(v.as_ref().clone()),
                None => View::Mido(page.clone()),
            };
            let before = step(&mut ui, &open, 1);
            (page.phase, page.agreed) = (33, agreed);
            for tick in 2..6 {
                let now = step(&mut ui, &View::Mido(page.clone()), tick);
                assert!(now == before, "{tick}");
                assert!(ui.hits.is_empty());
            }
            (page.tag, page.keys) = ("fusion_pledge", vec![]);
            assert!(step(&mut ui, &View::Mido(page.clone()), 6) == before);
            for tick in 7..20 {
                step(&mut ui, &View::Mido(page.clone()), tick);
            }
            assert!(ui.layer().data().iter().all(|&c| c == 0));
        }
    }

    #[test]
    fn only_live_special_fusion_components_can_confirm() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut inputs = Controls::default();
        let mut page = Page {
            tag: "fusion_special",
            phase: 27,
            special: true,
            components: vec![sample(); 4],
            results: vec![sample()],
            rows: vec!["???".into()],
            keys: vec![Action(Pad::A, "OK")],
            charges: vec![Some(0)],
            ..Page::default()
        };
        let pick = |ui: &Ui| ui.hit((128. / 1280., 300. / 720.), false);
        for (tick, tag, phase, enabled) in [
            (1, "fusion_special", 27, true),
            (2, "fusion_special_notice", 27, false),
            (3, "fusion_special", 33, false),
        ] {
            page.tag = tag;
            page.phase = phase;
            let v = View::Mido(page.clone());
            ui.update(&v, tick, None);
            assert_eq!(pick(&ui), enabled.then_some(Intent::Move(0)));
            let mut input = InputState::default();
            inputs.apply(&v, &mut input, Some(Intent::Move(0)));
            assert_eq!(input.buttons.contains(Pad::A), enabled);
        }
    }
    #[test]
    fn browsing_confirmed_skills_cannot_press_fusion() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut controls = Controls::default();
        let entry = crate::battle::Entry {
            rank: 0,
            name: "Dia".into(),
            icon: None,
            detail: "5 MP".into(),
            id: Some(7),
        };
        let mut page = Page {
            tag: "fusion_confirm",
            phase: 19,
            special: true,
            capacity: 4,
            rows: vec!["Dia".into(), "Patra".into()],
            results: vec![sample()],
            staged: vec![entry.clone(), entry],
            keys: vec![Action(Pad::A, "Fusion")],
            ..Page::default()
        };
        let view = View::Mido(page.clone());
        ui.update(&view, 1, None);
        let click = |ui: &Ui, x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
        assert_eq!(click(&ui, 1200., 34.), None);
        let mut i = InputState::default();
        controls.apply(&view, &mut i, click(&ui, 230., 300.));
        assert_eq!(i.buttons, Pad::DOWN);
        page.row = 1;
        let view = View::Mido(page);
        for t in 2..16 {
            ui.update(&view, t, None);
            let mut i = InputState::default();
            controls.apply(&view, &mut i, None);
            assert!(!i.buttons.contains(Pad::A));
        }
        let mut i = InputState::default();
        controls.apply(&view, &mut i, click(&ui, 230., 300.));
        assert!(i.buttons.is_empty());
        controls.apply(&view, &mut i, click(&ui, 490., 694.));
        assert_eq!(i.buttons, Pad::A);
    }
    #[test]
    fn the_cards_leave_once_all_are_scanned_and_return_for_an_accident() {
        use crate::mido::{Scan, Stamp::*};
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut at = |ticks: std::ops::Range<u64>, cards| {
            let mut scan = Scan::of(vec![sample(); 2], cards);
            scan.keys = vec![Action(Pad::X, "Skip")];
            let view = View::Scan(scan);
            for tick in ticks {
                ui.hints_changed |= ui.scanned.sample(&view);
                ui.update(&view, tick, None);
                // Skip is there all the time.
                assert!(!ui.hits.is_empty());
            }
            let pixel = |x| ui.canvas.pixel(x, 90).unwrap().alpha() != 0;
            [pixel(960), pixel(1240)]
        };
        assert_eq!(at(1..200, [Scanned(8), Portrait, Portrait]), [true; 2]);
        assert_eq!(at(200..205, [Scanned(8), Scanned(4), Portrait]), [true; 2]);
        // The last one can be seen for half a second.
        let all = [Scanned(8), Scanned(8), Portrait];
        assert_eq!(at(205..234, all), [true; 2]);
        assert_eq!(at(234..242, all), [false, true]);
        assert_eq!(at(242..400, all), [false; 2]);
        assert_eq!(at(400..402, [Error(0), Scanned(8), Portrait]), [true; 2]);
    }
    #[test]
    fn pledge_fades_the_skills_and_retires_hits_before_scan() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let skill = crate::battle::Entry {
            rank: 0,
            name: "Dia".into(),
            icon: None,
            detail: "5 MP".into(),
            id: Some(7),
        };
        let mut page = Page {
            tag: "fusion_pledge",
            capacity: 4,
            rows: vec!["Dia".into(); 4],
            staged: vec![skill; 4],
            keys: vec![Action(Pad::X, "Skip")],
            ..Page::default()
        };
        for (frame, fade) in [0, 128, 255, 255, 0].into_iter().enumerate() {
            page.pledge_fade = fade;
            ui.update(&View::Mido(page.clone()), frame as u64 + 1, None);
            assert_eq!(ui.hits.is_empty(), fade != 0);
            if fade == 255 {
                assert!(ui.canvas.data().iter().all(|&c| c == 0));
            } else {
                // Dark with the page, and no more see-through.
                let pixel = ui.canvas.pixel(300, 290).unwrap();
                assert_eq!(pixel.alpha(), 255);
                assert!(pixel.red() <= 255 - fade);
            }
        }
    }
    #[test]
    fn a_dropdown_takes_the_clicks_from_the_conditions_behind_it() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut page = Page {
            tag: "fusion_conditions",
            phase: 7,
            rows: vec!["Race".into(), "Skill Type".into(), "Skill Name".into()],
            values: vec!["Don't specify".into(); 3],
            total: 3,
            row: 1,
            ..Page::default()
        };
        let at = |ui: &Ui, x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
        ui.update(&View::Mido(page.clone()), 1, None);
        assert_eq!(at(&ui, 942., 117.), Some(Intent::Move(1)));
        page.tag = "fusion_filter";
        page.parent = Some((page.rows.clone(), page.row));
        page.rows = ["Don't specify", "Phys", "Gun", "Fire"]
            .map(String::from)
            .to_vec();
        page.total = 4;
        for t in 2..40 {
            ui.update(&View::Mido(page.clone()), t, None);
        }
        assert_eq!(at(&ui, 942., 117.), None);
        assert_eq!(at(&ui, 1100., 115.), Some(Intent::Move(1)));
        assert_eq!(at(&ui, 1100., 190.), Some(Intent::Move(3)));
    }
    #[test]
    fn owned_special_result_can_still_be_inspected_in_both_layouts() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let result = Demon {
            name: "Black Frost".into(),
            stock: true,
            ..sample()
        };
        let mut page = Page {
            tag: "fusion_result",
            phase: 26,
            special: true,
            total: 1,
            rows: vec![result.name.clone()],
            results: vec![result],
            unregistered: vec![false],
            ..Default::default()
        };
        for (tick, horizontal, intent) in [(1, false, Intent::Move(0)), (2, true, Intent::Camp(0))]
        {
            page.horizontal = horizontal;
            let view = View::Mido(page.clone());
            ui.update(&view, tick, None);
            let hit = ui.hit(
                (1064. / 1280., if horizontal { 250. } else { 95. } / 720.),
                false,
            );
            assert_eq!(hit, Some(intent));
            let mut input = InputState::default();
            Controls::default().apply(&view, &mut input, hit);
            assert_eq!(input.buttons, Pad::A);
        }
    }
    #[test]
    fn switched_results_use_absolute_hits_after_scrolling() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut page = Page {
            tag: "fusion_result",
            phase: 11,
            total: 34,
            start: 3,
            row: 0,
            horizontal: true,
            rows: vec!["Name".into(); 4],
            results: vec![sample(); 4],
            unregistered: vec![false, true, true, true],
            ..Page::default()
        };
        for (tick, (horizontal, first, row, x, y, goal, key)) in [
            (true, 3, 0, 1014., 250., Intent::Camp(4), Pad::RIGHT),
            (false, 0, 3, 1000., 190., Intent::Move(3), Pad::A),
            (true, 3, 2, 900., 250., Intent::Camp(3), Pad::LEFT),
        ]
        .into_iter()
        .enumerate()
        {
            page.horizontal = horizontal;
            page.start = first;
            page.row = row;
            let view = View::Mido(page.clone());
            ui.update(&view, 10 + tick as u64, None);
            let hit = ui.hit((x / 1280., y / 720.), false);
            assert_eq!(hit, Some(goal));
            let mut input = InputState::default();
            Controls::default().apply(&view, &mut input, hit);
            assert_eq!(input.buttons, key);
        }
    }
    #[test]
    fn recommendation_hits_follow_the_right_hand_paper_and_only_live_rows() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut page = Page {
            tag: "mido",
            phase: 2,
            horizontal: true,
            rows: ["Fusion", "Book", "Status", "Talk"]
                .map(String::from)
                .to_vec(),
            ..Page::default()
        };
        for n in 0..=3 {
            page.results = vec![sample(); n];
            page.pairs = vec![[sample(), sample()]; n];
            ui.update(&View::Mido(page.clone()), n as u64 + 1, None);
            for i in 0..3 {
                let y = (105. + 50. * i as f32) / 720.;
                assert_eq!(ui.hit((128. / 1280., y), false), None);
                let hit = ui.hit((1050. / 1280., y), false);
                if i < n {
                    assert_eq!(hit, Some(Intent::Preview(i)));
                } else {
                    assert!(!matches!(hit, Some(Intent::Preview(_))));
                }
            }
            // The menu stays where it is below them.
            let y = 300. / 720.;
            for i in 0..4 {
                let x = (900. + 90. * i as f32) / 1280.;
                assert_eq!(ui.hit((x, y), false), Some(Intent::Camp(i)));
            }
        }
    }
}
