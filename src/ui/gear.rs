//! Equip's list of a kind of gear, on the sheet beside its wearer, as on the
//! lower screen: the tabs, the piece being worn, and what could replace it.
use super::{shop::Lower, *};
use crate::shop::{Item, Shop, FITTING_TOP as TOP};
use std::cmp::Ordering;

pub(super) const WIDE: i32 = 700;
const TONE: u32 = 0xf79600;
const FIRST: i32 = 353;
const FOOT: i32 = glass::FOOT;
/// How tall the rows are together.
const ROWS: i32 = FOOT - FIRST - 1;
const RIGHT: i32 = 668;
/// The tabs' row, in lower-screen pixels.
const TABS: Lower = Lower {
    x: 0,
    y: TOP,
    wide: WIDE as f32 / 320.,
    tall: 2.1,
};

/// Left and right of each column of numbers.
#[derive(Clone, Copy)]
struct Columns {
    stat: [i32; 2],
    /// The change, or the MP of armor.
    second: [i32; 2],
    target: Option<[[i32; 2]; 2]>,
    have: [i32; 2],
}

impl Columns {
    fn of(v: &Shop) -> Self {
        if v.items.iter().any(|i| i.gun_range.is_some()) {
            Self {
                stat: [262, 340],
                second: [350, 428],
                target: Some([[440, 540], [544, 604]]),
                have: [608, 662],
            }
        } else {
            Self {
                stat: [300, 390],
                second: [408, 498],
                target: None,
                have: [582, 650],
            }
        }
    }
}

fn stats(item: &Item) -> [Option<u32>; 2] {
    match item.armor {
        Some([hp, mp]) => [Some(hp.into()), Some(mp.into())],
        None => [item.power, None],
    }
}

fn tone(value: u32, base: Option<u32>, plain: u32, on: bool) -> u32 {
    match (value.cmp(&base.unwrap_or(value)), on) {
        (Ordering::Equal, _) => plain,
        (Ordering::Greater, true) => 0x73df21,
        (Ordering::Greater, false) => 0x008200,
        (Ordering::Less, true) => 0xff4838,
        (Ordering::Less, false) => 0xde0c10,
    }
}

impl Ui {
    pub(super) fn gear(&mut self, v: &Shop) {
        self.sheet_page();
        let cols = Columns::of(v);
        self.rect([0, TOP, WIDE, 22], 0, 255);
        self.gear_tabs(v);
        self.rect([0, TOP + 22, WIDE, 1], 0x633c00, 255);
        self.rect([0, TOP + 23, WIDE, 33], TONE, 255);
        self.rect([0, TOP + 56, WIDE, 22], 0, 255);
        self.glass([0, TOP + 78, WIDE, FOOT - TOP - 78]);
        for (y, h) in [(TOP + 23, 33), (TOP + 78, FOOT - TOP - 78)] {
            for [l, r] in [cols.stat, cols.second] {
                self.rect([l, y, r - l, h], 0, 30);
            }
        }
        self.gear_heads(v, cols);
        if let Some(worn) = &v.equipped {
            self.gear_row(worn, None, cols, [0, TOP + 23, 33], false);
        }
        let step = 27.min(ROWS / v.items.len().max(1) as i32);
        self.rules([14, FIRST, RIGHT - 14], step, ROWS / step);
        self.scroll_track(
            [RIGHT + 5, FIRST - 1, 24, ROWS],
            v.start,
            v.items.len(),
            v.count,
        );
        // No row is raised behind the box that sorts them.
        let up = v.menu.is_none().then_some(v.row);
        for on in [false, true] {
            for (i, item) in v.items.iter().enumerate() {
                if (Some(i) == up) != on {
                    continue;
                }
                // The bar has to hold the framed icon above its red edge.
                let (x, up, down) = if on { (7, 8, 3) } else { (14, 0, 0) };
                let y = FIRST + step * i as i32 - up;
                let area = [x, y, RIGHT - x, step + up + down];
                if on {
                    self.lit_bar(area);
                }
                let base = v.equipped.as_ref();
                self.gear_row(item, base, cols, [x, y, area[3]], on);
                if v.tag == "equipment" {
                    self.hits.push((area, Intent::Move(v.start + i)));
                }
            }
        }
        if let Some(menu) = &v.menu {
            self.edge = None;
            let rows: Vec<&str> = menu.rows.iter().map(String::as_str).collect();
            self.sort_over([0, TOP, WIDE, FOOT - TOP], &rows, menu.row);
        }
        self.all_keys = true;
        self.gear_footer(WIDE, &v.help, &v.keys);
        self.all_keys = false;
    }

    /// What is on show, and what L and R turn to.
    fn gear_tabs(&mut self, v: &Shop) {
        let (index, wide) = match v.title {
            "Sword" => (265, 32.),
            "Gun" => (266, 36.),
            "Bullet" => (267, 46.),
            "Head" => (268, 46.),
            "Upper Body" => (269, 46.),
            "Lower Body" => (270, 46.),
            _ => (271, 80.),
        };
        let area = TABS.mark(160. - wide / 2., 0.5, 160. + wide / 2., 9.5);
        // The shops have pictures of their own for these, in small letters.
        let canvas = &mut self.canvas;
        if self.translate || !self.art.sprite(canvas, "commandmenu", 1, index, area, 1.) {
            self.iv_name(area, TONE, v.title, 0.5);
        }
        let pair = [Pad::L, Pad::R].map(|key| {
            let label = v.keys.iter().find(|a| a.0 == key).map(|a| a.1);
            match label {
                Some("Sword") => 103,
                Some("Gun") => 104,
                Some("Bullet") => 105,
                Some("Head") => 106,
                Some("Body") => 107,
                Some("Legs") => 108,
                Some("Acc.") => 109,
                _ => 0,
            }
        });
        // The keys go while an order is being chosen. Their labels stay.
        if pair != [0; 2] {
            self.gear_sides = (v.title, pair);
        } else if self.gear_sides.0 != v.title {
            return;
        }
        self.lower_tabs(TABS, self.gear_sides.1);
    }

    fn gear_heads(&mut self, v: &Shop, cols: Columns) {
        let armor = v.items.first().is_some_and(|i| i.armor.is_some());
        let (stat, second) = match v.title {
            _ if armor => ((131, 24., "HP"), (132, 24., "MP")),
            "Gun" | "Bullet" => ((0, 0., "Base Power"), (0, 0., "Change")),
            _ => ((126, 32., "Power"), (0, 0., "Change")),
        };
        let mut heads = vec![
            ([44, 110], (125, 24., "Name")),
            (cols.stat, stat),
            (cols.second, second),
            (cols.have, (134, 24., "Have")),
        ];
        if let Some([target, hits]) = cols.target {
            heads.push((target, (0, 0., "Target")));
            heads.push((hits, (0, 0., "Hits")));
        }
        for ([l, r], (index, wide, label)) in heads {
            let y = TOP + 56;
            if index == 0 {
                // As heavy as the captions the game has pictures of.
                for x in [l, l + 1] {
                    self.iv_name([x, y + 1, r - l, 20], TONE, label, 0.5);
                }
            } else {
                let w = (wide * TABS.tall) as i32;
                let area = [(l + r - w) / 2, y + 1, w, 21];
                self.lower_caption(area, index, TONE, label);
            }
        }
    }

    /// A piece, compared with the one it would replace.
    fn gear_row(
        &mut self,
        item: &Item,
        base: Option<&Item>,
        cols: Columns,
        [x, y, h]: [i32; 3],
        on: bool,
    ) {
        // The red edge takes some of the bar's foot.
        let mid = y + if on { (h - 7) / 2 } else { h / 2 };
        let (size, tall) = if on { (22.min(h - 14), 30) } else { (22, 25) };
        let plain = if on { 0xffffff } else { 0 };
        let left = if on { x + 15 } else { 36 };
        if on {
            // Clear of the light, which is painted again and again.
            let around = |by: i32| {
                let wide = size + 2 * by;
                [left - by, mid - size / 2 - by, wide, wide]
            };
            self.cut(around(3), 0xffffff, 4);
            self.cut(around(1), 0, 3);
        }
        self.tile(item.icon, [left, mid, size], false);
        if item.worn {
            let mark = [left - 8, mid + size / 2 - 12, 12, 14];
            self.art
                .sprite(&mut self.canvas, "icon", 1, 0x8000 | 47, mark, 1.);
        }
        let from = left + size + if on { 9 } else { 6 };
        let room = cols.stat[0] - 6 - from;
        let top = mid - tall / 2 + if on { 0 } else { 1 };
        self.iv_text([from, top, room, tall], plain, &item.name, 0.);
        let figure = if on { 26 } else { 24 };
        let line = |[l, r]: [i32; 2]| [l + 4, mid - figure / 2, r - l - 14, figure];
        let [value, mp] = stats(item);
        let [was, was_mp] = base.map_or([None; 2], stats);
        if let Some(n) = value {
            let ink = tone(n, was, plain, on);
            self.iv_number(line(cols.stat), ink, &n.to_string(), 1.);
            if let Some(was) = was.filter(|_| mp.is_none()) {
                self.iv_number(line(cols.second), ink, &shop::change(n, was), 1.);
            }
        }
        if let Some(n) = mp {
            let ink = tone(n, was_mp, plain, on);
            self.iv_number(line(cols.second), ink, &n.to_string(), 1.);
        }
        if let (Some([target, hits]), Some((scope, times))) = (cols.target, &item.gun_range) {
            let [l, r] = target;
            self.iv_text([l, mid - 12, r - l, 24], plain, scope, 0.5);
            let [l, r] = hits;
            self.iv_number([l, mid - figure / 2, r - l, figure], plain, times, 0.5);
        }
        self.iv_number(line(cols.have), plain, &item.have.to_string(), 1.);
    }
}
