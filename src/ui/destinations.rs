use super::*;
use crate::{quest::Challenges, town::Town};
use tiny_skia::{FillRule, Paint, PathBuilder, Transform};

/// The lower screen's green, for the selected row and its pointer.
pub(super) const GREEN: u32 = 0x73df21;
/// A quest that is over: its icon and its mark.
const DONE: u32 = 0xf79600;
const EDGE: [u8; 3] = [0x73, 0xdf, 0x21];
const MIDDLE: [u8; 3] = [0x5a, 0xb2, 0x18];

/// How a menu's rows look.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Look {
    /// Camp and its like.
    Glossy,
    /// The same rows with the lower screen's green and moving pointer.
    Green,
    /// As on the lower screen, over paper that is already there.
    Striped,
}

/// How the pointer moves.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Motion {
    /// Right and back, in fourteen display ticks.
    Sways,
    /// Small and large in turn, sixteen ticks each, as in the towns.
    Beats,
}

/// Where the lower screen's rows go on this one.
#[derive(Clone, Copy)]
struct Bars {
    sides: [i32; 2],
    /// How far either end takes to fade out.
    fades: [i32; 2],
    text: i32,
    framed: bool,
}

impl Bars {
    /// None for the design that has Camp's rows instead.
    fn of(design: usize) -> Option<Self> {
        let (sides, fades, text) = match crate::settings::TOWN_LISTS[design] {
            "A" => ([770, 1262], [0, 130], 818),
            // The pointer has to stay on the solid part.
            "B" => ([770, 1280], [90, 0], 892),
            "C" => ([814, 1250], [0, 0], 862),
            _ => return None,
        };
        Some(Self {
            sides,
            fades,
            text,
            framed: fades == [0; 2],
        })
    }
}

impl Bars {
    /// The black row goes on for longer, so that the others are gone where
    /// it ends.
    fn raised(self) -> Self {
        let [l, r] = self.sides;
        let [left, right] = self.fades;
        Self {
            sides: [l - left * 3 / 5, r + right * 3 / 5],
            fades: [left * 5 / 4, right * 5 / 4],
            ..self
        }
    }
}

impl Motion {
    /// Guest pixels it has moved right, or grown.
    fn step(self, tick: u64) -> i32 {
        match self {
            Self::Sways => [0, 0, 0, 1, 2, 2, 1][(tick % 14) as usize / 2],
            Self::Beats => (tick / 16 % 2) as i32,
        }
    }

    /// Where it is, `home` being its leftmost place at full size.
    fn place(self, [x, y, w, h]: Box2, step: i32) -> Box2 {
        match self {
            Self::Sways => [x + (step * w + 3) / 6, y, w, h],
            Self::Beats if step == 1 => [x, y, w, h],
            Self::Beats => [x, y + (h + 6) / 12, w - (w + 3) / 6, h - (h + 6) / 12 * 2],
        }
    }
}

// The lower screen's pointer: a dark arrow with a bright edge, on a grid of
// seven by fourteen.
pub(super) fn pointer(dst: &mut impl Surface, bounds: Box2) {
    let (dst, grid) = dst.parts();
    let [x, y, w, h] = grid.line(bounds).map(|v| v as f32);
    let edge = [
        (0., 0.),
        (0.3, 0.),
        (7., 6.7),
        (7., 7.3),
        (0.3, 14.),
        (0., 14.),
    ];
    let middle = [
        (1., 3.),
        (1.6, 3.),
        (5., 6.4),
        (5., 7.6),
        (1.6, 11.),
        (1., 11.),
    ];
    for (points, [r, g, b]) in [(&edge[..], EDGE), (&middle[..], MIDDLE)] {
        let mut path = PathBuilder::new();
        path.move_to(x + points[0].0 * w / 7., y + points[0].1 * h / 14.);
        for (px, py) in &points[1..] {
            path.line_to(x + px * w / 7., y + py * h / 14.);
        }
        path.close();
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, b, 255);
        if let Some(path) = path.finish() {
            dst.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
}

#[test]
fn the_pointer_of_a_town_grows_and_shrinks_in_place() {
    let steps: Vec<_> = (0..64).map(|t| Motion::Beats.step(t)).collect();
    assert!(steps
        .chunks(16)
        .zip([0, 1, 0, 1])
        .all(|(c, v)| c.iter().all(|s| *s == v)));
    let home = [100, 50, 12, 24];
    assert_eq!(Motion::Beats.place(home, 1), home);
    assert_eq!(Motion::Beats.place(home, 0), [100, 52, 10, 20]);
}

#[test]
fn every_town_list_moves_its_pointer_without_a_trace() {
    for design in 0..crate::settings::TOWN_LISTS.len() {
        for count in [1, 7, 20] {
            let mut ui = Ui::new(None, 1.6).unwrap();
            ui.town_list(design);
            let view = View::Town(Town {
                area: 0,
                rows: (0..count).map(|i| format!("Place {i}")).collect(),
                row: count / 2,
                image: None,
                help: Default::default(),
                keys: vec![],
            });
            for tick in 1..=64 {
                ui.update(&view, tick, None);
            }
            let small = ui.layer().data().to_vec();
            for tick in 65..=80 {
                ui.update(&view, tick, None);
            }
            assert!(ui.damage.is_some() && ui.layer().data() != small);
            for tick in 81..=96 {
                ui.update(&view, tick, None);
            }
            assert!(ui.layer().data() == small, "{design} with {count} rows");
            // A new choice shows at once.
            ui.town_list((design + 1) % 4);
            ui.update(&view, 97, None);
            assert!(ui.layer().data() != small);
            let rows = ui.hits.iter().filter(|h| matches!(h.1, Intent::Move(_)));
            assert_eq!(rows.count(), count);
        }
    }
}

#[test]
fn the_pointer_sways_and_repaints_alone() {
    let step: Vec<_> = (0..14).step_by(2).map(|t| Motion::Sways.step(t)).collect();
    assert_eq!(step, [0, 0, 0, 1, 2, 2, 1]);
    let mut ui = Ui::new(None, 1.6).unwrap();
    let shop = View::Shop(crate::shop::Shop {
        tag: "shop_home",
        menu: Some(crate::shop::Menu {
            caption: "Shop",
            rows: vec!["Buy".into(), "Sell".into()],
            row: 0,
        }),
        ..Default::default()
    });
    for tick in 1..=28 {
        ui.update(&shop, tick, None);
    }
    let rest = ui.layer().data().to_vec();
    ui.update(&shop, 29, None);
    assert!(ui.layer().data() == rest);
    for tick in 30..=36 {
        ui.update(&shop, tick, None);
    }
    assert!(ui.damage.is_some() && ui.layer().data() != rest);
    // A cycle later nothing is left behind.
    for tick in 37..=42 {
        ui.update(&shop, tick, None);
    }
    assert!(ui.layer().data() == rest);
}

impl Ui {
    /// The pointer in a black row, where `home` is its leftmost place.
    pub(super) fn arrow(&mut self, home: Box2, motion: Motion) {
        let step = motion.step(self.tick);
        pointer(&mut self.canvas, motion.place(home, step));
        // A menu on its way in or out is repainted whole.
        if self.canvas.shift == [0; 2] && self.still.is_none() {
            self.arrow = Some((home, motion, step));
        }
    }
    /// Move the pointer alone, on a page that otherwise rests.
    pub(super) fn step_arrow(&mut self) {
        let moved = |a: &(Box2, Motion, i32)| a.1.step(self.tick) != a.2;
        let Some((home, motion, _)) = self.arrow.filter(moved) else {
            return;
        };
        let [x, y, w, h] = home;
        let patch = [x - 1, y - 1, w + w / 3 + 3, h + 2];
        self.rect(patch, 0, 255);
        self.arrow(home, motion);
        let [x, y, w, h] = place(patch, self.canvas.zoom);
        self.damage = Some([[x, y, x + w, y + h].map(|v| v as u32)]);
        self.revision += 1;
    }
    pub(super) fn travel_help(&mut self, [x, y, w, h]: Box2, lines: &[String; 2]) {
        self.plate([x, y, w, h], false);
        for (i, line) in lines.iter().enumerate() {
            let top = if lines[1].is_empty() {
                y + h / 4
            } else {
                y + i as i32 * h / 2
            };
            self.align([x + 12, top, w - 24, h / 2], PAPER, 30., line, 0.);
        }
    }
    pub(super) fn destination(
        &mut self,
        b: Box2,
        label: &str,
        i: usize,
        active: bool,
        enabled: bool,
    ) {
        self.menu_row(b, label, i, [active, enabled], Look::Glossy);
    }
    pub(super) fn menu_row(
        &mut self,
        [x, y, w, h]: Box2,
        label: &str,
        i: usize,
        [active, enabled]: [bool; 2],
        look: Look,
    ) {
        let shift = if enabled {
            (self.row_lift(i) * 16.).round() as i32
        } else {
            0
        };
        let b = [x - shift, y, w + shift, h];
        let pointed = [x + 12 - shift, y + h / 2 - 10, 10, 20];
        let striped = look == Look::Striped;
        if active && look != Look::Glossy {
            self.rect(b, 0, 255);
            if striped {
                self.rect([b[0], y + h - 3, b[2], 3], 0x5a595a, 255);
            }
            self.rect([x - shift, y, 4, h], GREEN, 255);
            let motion = if striped {
                Motion::Sways
            } else {
                Motion::Beats
            };
            self.arrow(pointed, motion);
        } else if active {
            self.rect(b, 0x040608, 248);
            self.rect([x - shift, y, 4, h], LIME, 255);
            pointer(&mut self.canvas, pointed);
        } else if striped {
            // The row last left is still drawing back over the frame.
            self.rect([x - shift, y, shift, h], 0xebe7eb, 255);
        } else {
            self.rect(b, 0xe6e5e8, 248);
            self.art
                .sprite(&mut self.canvas, "partypanel", 2, 0, b, 0.16);
            self.rect([x, y + h - 1, w, 1], 0x68686a, 220);
        }
        let tone = match look {
            Look::Glossy if active => LIME,
            _ if active => GREEN,
            Look::Striped => 0,
            _ => INK,
        };
        if striped {
            let tall = (h - 13).min(30);
            let b = [x + 27, y + (h - tall) / 2 - 1, w - 31, tall];
            self.iv_strike(b, tone, label, 0., ink::Strike::Text, 1.);
        } else {
            let px = (h - 3).min(34) as f32;
            self.align([x + 27, y, w - 31, h], tone, px, label, 0.);
        }
        if enabled {
            self.hits.push((b, Intent::Move(i)))
        }
    }
    pub(super) fn town(&mut self, v: &Town) {
        let step = (456 / v.rows.len() as i32).min(57);
        self.actions_at(&self.current(&v.keys), 1252, 38);
        let n = v.rows.len() as i32;
        let h = step * n;
        self.frame_page([0, 104, 1280, 480]);
        // The rows appear from the top down, then the view comes in.
        let level = self.popups.opened(popup::Kind::Town) as f32;
        let shown = |y: f32| {
            let row = ((y - 118.) / step as f32).floor().clamp(0., (n - 1) as f32);
            ((level - row.min(8.)) / 6.).clamp(0., 1.)
        };
        self.popup([700, 104, 580, h + 24], 0., shown, |ui| {
            if let Some(shape) = Bars::of(ui.town_list) {
                return ui.town_bars(v, shape, step);
            }
            ui.rect([808, 112, 448, h + 12], INK, 243);
            for (i, name) in v.rows.iter().enumerate() {
                let b = [814, 118 + step * i as i32, 436, step];
                ui.menu_row(b, name, i, [i == v.row, true], Look::Green);
            }
        });
        let part = ((level - 4.) / 10.).clamp(0., 1.);
        self.slide_in([20, 200, 0, 380], part, |ui| ui.town_view(v));
    }
    /// The lower screen's rows: striped and grey, the chosen one a taller
    /// black bar. It draws them sixteen pixels apart.
    fn town_bars(&mut self, v: &Town, shape: Bars, step: i32) {
        const TOP: i32 = 118;
        let at = |n: f32| (n * step as f32 / 16.).round() as i32;
        let [l, r] = shape.sides;
        let n = v.rows.len() as i32;
        if shape.framed {
            self.rect([808, 112, 448, step * n + 12], INK, 243);
        }
        for (i, name) in v.rows.iter().enumerate() {
            let y = TOP + step * i as i32;
            for k in 0..15 {
                let (top, end) = (at(k as f32), at(k as f32 + 1.));
                let light = 28 * (i as i32 * 16 + k) / (16 * n);
                let shade = (196 + light - 11 * (k % 2)) as u32 * 0x010101;
                self.bar(shape, [y + top, end - top], shade, 240.);
            }
            // The black row hides the lines on either side of it, also where
            // it fades out.
            let hidden = i == v.row || i + 1 == v.row;
            let last = (224 + 28 * i as i32 / n) as u32 * 0x010101;
            let (color, alpha) = if hidden {
                (last, 240.)
            } else {
                (0x464646, 255.)
            };
            self.bar(shape, [y + at(15.), step - at(15.)], color, alpha);
            if i != v.row {
                let px = step as f32 * 0.68;
                self.align(
                    [shape.text, y, r - shape.text, step - 3],
                    0x313031,
                    px,
                    name,
                    0.,
                );
            }
            self.hits.push(([l, y, r - l, step], Intent::Move(i)));
        }
        let Some(name) = v.rows.get(v.row) else {
            return;
        };
        let y = TOP + step * v.row as i32;
        self.bar(shape.raised(), [y - at(4.), at(22.)], 0, 255.);
        let x = shape.text + at(4.5);
        self.align(
            [x, y, r - x, step - 3],
            0xffffff,
            step as f32 * 0.74,
            name,
            0.,
        );
        let home = [shape.text - at(7.5), y + at(1.), at(6.), at(12.)];
        self.arrow(home, Motion::Beats);
    }
    fn bar(&mut self, shape: Bars, [y, h]: [i32; 2], color: u32, alpha: f32) {
        let [l, r] = shape.sides;
        let [left, right] = shape.fades;
        let faint = |i: i32, n: i32| (alpha * (i as f32 + 0.5) / n as f32) as u8;
        for i in 0..left {
            self.rect([l + i, y, 1, h], color, faint(i, left));
        }
        for i in 0..right {
            self.rect([r - 1 - i, y, 1, h], color, faint(i, right));
        }
        self.rect([l + left, y, r - l - left - right, h], color, alpha as u8);
    }
    fn town_view(&mut self, v: &Town) {
        if let Some(Some(_)) = v.image.and_then(|id| self.previews.get(&id)) {
            // A thin white frame, with a shadow to its lower right.
            self.rect([46, 463, 406, 10], 0x242424, 225);
            self.rect([442, 227, 10, 236], 0x242424, 225);
            self.rect([36, 217, 406, 246], 0xffffff, 255);
            self.scenery();
        }
        self.town_help([36, 486, 580, 74], &v.help);
    }
    /// The lower screen's striped paper, less see-through as there is a
    /// scene behind it here.
    fn town_help(&mut self, [x, y, w, h]: Box2, lines: &[String; 2]) {
        if lines.iter().all(String::is_empty) {
            return;
        }
        self.rect([x, y, w, h], 0xd8d8d8, 238);
        for i in 0..(h - 3) / 4 {
            self.rect([x, y + 4 * i, w, 2], 0xe6e6e6, 238);
        }
        self.rect([x, y + h - 3, w, 3], 0x262626, 235);
        for (i, line) in lines.iter().enumerate() {
            let at = [x + 20, y + 3 + 33 * i as i32, w - 32, 32];
            self.iv_text(at, 0x313031, line, 0.);
        }
    }
    fn quest_body(&mut self, body: &[Vec<(String, bool)>]) {
        let width = |ui: &Self, s: &str, px: f32| {
            ui.iv_font.label_width(s, px).unwrap_or_else(|| {
                let font = ui.font.as_scaled(px);
                s.chars()
                    .map(|ch| font.h_advance(font.glyph_id(ch)))
                    .sum::<f32>()
            })
        };
        let mut px = (290. / body.len().max(1) as f32).clamp(20., 34.);
        for line in body {
            let w = line.iter().map(|(s, _)| width(self, s, px)).sum::<f32>();
            px = px.min(730. * px / w.max(1.));
        }
        let line_height = (px * 1.17).min(326. / body.len().max(1) as f32).round() as i32;
        for (i, line) in body.iter().enumerate() {
            let mut x = 47.;
            let y = 221 + i as i32 * line_height;
            for (text, red) in line {
                let w = width(self, text, px);
                self.align(
                    [x as i32, y, w.ceil() as i32 + 13, line_height],
                    if *red { 0xb11d08 } else { INK },
                    px,
                    text,
                    0.,
                );
                x += w;
            }
        }
    }

    /// A tab below the sheet, with its lower corner cut.
    fn quest_tab(&mut self, [x, y, w, h]: Box2, label: &str, on: bool) {
        let color = if on { 0x86e832 } else { 0xb9b6b2 };
        self.rect([x + 3, y, w, h + 3], 0x1a1a1a, 160);
        self.rect([x, y, w, h - 8], color, 255);
        for i in 0..8 {
            self.rect([x, y + h - 8 + i, w - i - 1, 1], color, 255);
        }
        self.text([x, y, w, h], if on { INK } else { 0x4c4a4c }, 26., label);
    }

    pub(super) fn challenges(&mut self, v: &Challenges) {
        self.page(glass::PAGE);
        let selected = &v.rows[v.row];
        let sheet = &v.sheet;
        // The name and the stars.
        self.rect([28, 36, 778, 53], 0x6f6d6f, 235);
        self.rect([28, 36, 517, 53], 0x060607, 255);
        for i in 0..27 {
            self.rect([545, 36 + i, 27 - i, 53 - 2 * i], 0x060607, 255);
        }
        let mut left = 40;
        if let Some(icon) = selected.icon {
            let tone = if selected.done { DONE } else { 0xffffff };
            self.toned_tile(icon, [left + 4, 62, 30], true, tone);
            left += 40;
        }
        self.align([left, 36, 548 - left, 53], PAPER, 36., &selected.name, 0.);
        for i in 0..8 {
            self.art.sprite(
                &mut self.canvas,
                "quest",
                0,
                match sheet.half_stars.saturating_sub(i * 2) {
                    0 => 6,
                    1 => 7,
                    _ => 5,
                },
                [581 + i as i32 * 27, 50, 25, 25],
                1.,
            );
        }
        self.rect([28, 89, 778, 43], 0x3b393b, 255);
        self.rect([28, 89, 382, 43], 0xffa000, 255);
        for i in 0..21 {
            self.rect([410, 89 + i, 21 - i, 43 - i * 2], 0xffa000, 255);
        }
        self.text([35, 89, 98, 43], 0x7a4600, 25., "Client");
        self.align([132, 89, 271, 43], INK, 29., &sheet.client, 0.);
        self.text([433, 89, 109, 43], 0xffb648, 25., "Reward");
        self.align([542, 89, 252, 43], PAPER, 28., &sheet.reward, 0.);
        self.rect([28, 132, 778, 72], 0xfcfafc, 236);
        self.rect([28, 132, 111, 72], 0x343031, 244);
        self.text([28, 132, 111, 72], PAPER, 28., "Task");
        for (i, line) in sheet.task.lines().take(2).enumerate() {
            self.align(
                [
                    145,
                    132 + 35 * i as i32,
                    657,
                    if sheet.task.contains('\n') { 36 } else { 72 },
                ],
                INK,
                30.,
                line,
                0.,
            );
        }
        // The text, on paper that stands a little off the backdrop.
        for shadow in [[806, 220, 5, 400], [34, 615, 772, 5]] {
            self.rect(shadow, 0x101010, 150);
        }
        self.glass([28, 213, 778, 402]);
        self.quest_body(&sheet.body);
        if selected.done || selected.status == "Taken" {
            self.art.sprite(
                &mut self.canvas,
                "quest",
                0,
                if selected.done { 43 } else { 42 },
                [563, 530, 222, 81],
                0.83,
            );
        }
        self.align([42, 557, 500, 50], INK, 29., &sheet.tally, 0.);
        // The list, with its heading.
        self.rect([825, 36, 428, 53], 0, 255);
        self.art.sprite(
            &mut self.canvas,
            "quest",
            0,
            if v.main { 130 } else { 131 },
            [837, 50, 276, 23],
            1.,
        );
        self.iv_number(
            [1123, 50, 118, 24],
            0xffffff,
            &format!("{}/{}", v.start + v.row + 1, v.total),
            1.,
        );
        self.rect([825, 89, 428, 34], 0xffa000, 255);
        self.art
            .sprite(&mut self.canvas, "quest", 0, 125, [924, 94, 110, 23], 1.);
        self.art.sprite(
            &mut self.canvas,
            "quest",
            0,
            if v.main { 126 } else { 127 },
            [1126, 94, 106, 23],
            1.,
        );
        let step = 49;
        self.glass([825, 123, 428, 500]);
        self.rect([1127, 128, 99, 490], 0x444444, 62);
        self.rules([837, 128, 389], step, 10);
        self.scroll_track([1227, 132, 24, 481], v.start, 10, v.total);
        for on in [false, true] {
            for (i, r) in v.rows.iter().enumerate() {
                let raised = i == v.row && v.sort.is_none();
                if raised != on {
                    continue;
                }
                let y = 128 + i as i32 * step;
                let lift = if raised { 6 } else { 0 };
                let x = 837 - lift;
                let area = [x, y - lift, 1226 - x, step + 2 * lift];
                if raised {
                    self.lit_bar(area);
                }
                if !v.switching && v.sort.is_none() {
                    self.hits.push((area, Intent::Move(v.start + i)));
                }
                self.quest_row(r, y, raised);
            }
        }
        if let Some(row) = v.sort {
            self.edge = None;
            let labels = ["Time", "Type", "Difficulty", "Incomplete", "Repeatable"];
            let list = [815, 29, 447, 596];
            let at = [1039, 155, step * 260 / 33, step];
            self.sort_box(list, at, &labels, row, true);
        }
        // The sheet's tabs. The keys that turn it are there if it has both.
        let mut left = 28;
        if v.sort.is_none() {
            let other = if v.main { "Note" } else { "Brief" };
            let turns = |a: &Action| matches!(a.1, "Info" | "Brief" | "Note");
            let both = v.keys.iter().any(turns);
            for (label, on) in [("Info", !sheet.brief), (other, sheet.brief)] {
                if on || both {
                    self.quest_tab([left + 4, 620, 104, 36], label, on);
                    left += 114;
                }
            }
            left += 6;
        }
        let keys = 1253 - self.shown_width(&v.keys);
        if !v.switching && v.help.iter().any(|s| !s.is_empty()) {
            let two = !v.help[1].is_empty();
            let area = [left, 628, (keys - 12).min(806) - left, 76];
            self.help_box(area);
            for (i, line) in v.help.iter().enumerate() {
                let y = if two { 635 + 33 * i as i32 } else { 651 };
                self.iv_text([left + 12, y, area[2] - 20, 29], 0x201e20, line, 0.);
            }
        }
        self.every_key(&v.keys, 1253, 646);
    }

    /// The plate of a quest that is on: white at the top, green below, and
    /// yellower to the right.
    fn bright_plate(&mut self, [x, y, w, h]: Box2, raised: bool) {
        // The raised row is black, where nothing casts a shadow.
        if !raised {
            self.cut([x + 2, y + 2, w, h], 0x8c8e8c, 4);
        }
        self.cut([x, y, w, h], 0, 4);
        let (wide, high) = (w - 4, h - 4);
        let mut plate = Pixmap::new(wide as u32, high as u32).unwrap();
        for (i, px) in plate.data_mut().chunks_exact_mut(4).enumerate() {
            let (i, last) = (i as i32, wide - 1);
            let (at, line) = (i % wide, i / wide);
            // Its corners are cut like those of the edge.
            if at.min(last - at) + line.min(high - 1 - line) < 3 {
                continue;
            }
            let down = line as f32 / (high - 1) as f32;
            let right = at as f32 / last as f32;
            let blue = 239. - 190. * down;
            let red = blue + 91. * right * down;
            px.copy_from_slice(&[red as u8, 255, blue as u8, 255]);
        }
        crate::iv_art::blit(&mut self.canvas, &plate, [x + 2, y + 2, wide, high], 1.);
    }

    fn quest_row(&mut self, r: &crate::quest::QuestRow, y: i32, raised: bool) {
        // Each icon and flag belongs to the same record as its title.
        if let Some(icon) = r.icon {
            let [x, mid, size] = if r.new {
                [845, y + 32, 21]
            } else {
                [843, y + 24, 28]
            };
            let tone = if r.done { DONE } else { 0xffffff };
            self.toned_tile(icon, [x, mid, size], raised && !r.new, tone);
        }
        if r.new {
            self.rect([829, y + 5, 52, 17], 0x3a3a3a, 120);
            self.art
                .sprite(&mut self.canvas, "quest", 0, 151, [825, y + 2, 56, 17], 1.);
            self.art
                .sprite(&mut self.canvas, "quest", 0, 150, [829, y + 4, 42, 13], 1.);
        }
        let left = 884;
        let width = 1124 - left;
        let color = match (raised, r.status) {
            (true, "Taken" | "Active") => 0x73df21,
            (false, "Taken" | "Active") => 0x008200,
            (true, _) if r.done => 0x737573,
            (true, _) => 0xffffff,
            _ if r.done => 0x5a595a,
            _ => 0,
        };
        if r.name.len() > 20 && r.name.contains(' ') {
            let at = r
                .name
                .match_indices(' ')
                .min_by_key(|(k, _)| k.abs_diff(r.name.len() / 2))
                .unwrap()
                .0;
            let (a, b) = r.name.split_at(at);
            let (top, height) = if raised { (0, 22) } else { (4, 20) };
            for (j, text) in [a, b.trim()].into_iter().enumerate() {
                self.iv_name(
                    [left, y + top + j as i32 * height, width, height],
                    color,
                    text,
                    0.,
                );
            }
        } else {
            let h = if raised { 25 } else { 22 };
            self.iv_name([left, y + 23 - h / 2, width, h], color, &r.name, 0.);
        }
        let (tone, stamp) = match r.status {
            "Delivery" => (0xc68ebd, 144),
            "On Hold" => (0xffffff, 146),
            "Taken" => (0, 143),
            "Active" => (0, 142),
            "Done" => (DONE, 147),
            _ => return,
        };
        match r.status {
            "Delivery" => self.cut([1130, y + 9, 93, 29], 0x5a1884, 3),
            "On Hold" => self.cut([1130, y + 9, 93, 29], 0xb11d08, 3),
            "Done" => (),
            _ => self.bright_plate([1129, y + 5, 95, 38], raised),
        }
        self.toned("quest", 0, stamp, [1130, y + 12, 93, 23], tone);
    }
}

impl Ui {
    pub(super) fn transit(&mut self, destination: &str, keys: &[Action]) {
        self.actions(keys);
        self.rect([901, 6, 338, 44], 0, 243);
        self.rect([901, 47, 338, 3], 0x83ce22, 255);
        self.iv_text([911, 12, 318, 30], 0xabff3a, destination, 0.5);
    }

    pub(super) fn terminal(&mut self, t: &crate::town::Terminal) {
        let x = 813;
        let w = 426;
        let step = 46;
        let height = t.rows.len() as i32 * step;
        let y = 322 - height / 2;
        self.actions_at(&t.keys, x + w, 6);
        self.rect([x - 6, y - 46, w + 12, height + 121], 0, 240);
        self.iv_text([x, y - 42, w, 30], 0xffffff, &t.origin, 0.5);
        self.rect([x, y - 7, w, 3], 0xf9a800, 255);
        self.silver_paper([x, y, w, height]);
        let gutter = if t.count > t.rows.len() { 26 } else { 0 };
        if gutter != 0 {
            self.scroll_track([x + w - 25, y, 24, height], t.first, t.rows.len(), t.count);
        }
        for (i, label) in t.rows.iter().enumerate() {
            let top = y + i as i32 * step;
            let active = i == t.row;
            let inset = if active {
                (6. * (1. - self.motion.lift(t.first + i))).round() as i32
            } else {
                6
            };
            let b = [x + inset, top, w - 2 * inset - gutter, step];
            if active {
                self.rect(b, 0, 255);
                self.rect([b[0], top + step - 3, b[2], 3], 0xc3080a, 255);
            }
            self.iv_text(
                [x + 8, top + 7, w - 16 - gutter, 30],
                if active { 0xffffff } else { 0 },
                label,
                0.5,
            );
            self.hits.push((b, Intent::Move(t.first + i)));
        }
        let foot = y + height + 5;
        self.art
            .sprite(&mut self.canvas, "common", 0, 0, [x, foot, w, 64], 1.);
        for (i, line) in t.help.iter().enumerate() {
            let offset = if t.help[1].is_empty() {
                17
            } else {
                3 + 30 * i as i32
            };
            self.iv_text([x + 10, foot + offset, w - 20, 28], 0, line, 0.);
        }
    }
}

#[test]
fn terminal_confirm_and_dialogue_do_not_share_a_destination_hit() {
    use crate::controls::Controls;
    use zakuro_core::services::hid::InputState;

    let mut ui = Ui::new(None, 1.6).unwrap();
    let view = View::Terminal(crate::town::Terminal {
        origin: "Sky".into(),
        rows: vec!["Mikado".into()],
        first: 0,
        count: 1,
        row: 0,
        keys: vec![Action(Pad::B, "Exit"), Action(Pad::A, "OK")],
        help: ["Go to the Mikado Terminal.".into(), String::new()],
    });
    let location = (1030. / 1280., 322. / 720.);
    let mut controls = Controls::default();
    ui.update(&view, 1, None);
    let hit = ui.hit(location, false);
    assert_eq!(hit, Some(Intent::Move(0)));
    let mut press = InputState::default();
    controls.apply(&view, &mut press, hit);
    assert_eq!(press.buttons, Pad::A);

    let locked = View::Transit("Mikado".into(), Vec::new());
    ui.update(&locked, 2, None);
    assert_eq!(ui.hit(location, false), None);
    let mut release = InputState::default();
    controls.apply(&locked, &mut release, hit);
    assert!(release.buttons.is_empty());

    let next = View::Transit("Mikado".into(), vec![Action(Pad::A, "Next")]);
    ui.update(&next, 3, None);
    assert_eq!(ui.hit(location, false), None);
    let mut release = InputState::default();
    controls.apply(&next, &mut release, hit);
    assert!(release.buttons.is_empty());
}

#[test]
fn quest_scroll_hits_use_absolute_rows_and_keep_the_sort_modal() {
    use crate::controls::Controls;
    use crate::quest::{QuestRow, Sheet};
    use zakuro_core::services::hid::InputState;
    let mut ui = Ui::new(None, 1.6).unwrap();
    let mut q = Challenges {
        rows: (0..10)
            .map(|i| QuestRow {
                id: 100 + i,
                name: format!("Quest {i}"),
                new: i == 5,
                icon: Some(27),
                status: "",
                done: false,
            })
            .collect(),
        main: false,
        switching: false,
        total: 14,
        row: 5,
        start: 4,
        sort: None,
        help: ["A quest in progress.".into(), String::new()],
        keys: vec![Action(Pad::B, "Back"), Action(Pad::A, "Take")],
        sheet: Sheet {
            client: "K".into(),
            reward: "0 Macca".into(),
            half_stars: 2,
            task: "Task".into(),
            body: vec![vec![("Test".into(), false)]],
            tally: String::new(),
            brief: false,
        },
    };
    let xy = |y: f32| (1000. / 1280., y / 720.);
    let view = View::Challenges(q.clone());
    ui.motion.advance(500, q.start + q.row, 1);
    ui.update(&view, 1, None);
    for (y, to, key) in [
        (150., 4, Pad::UP),
        (369., 9, Pad::A),
        (425., 9, Pad::A),
        (590., 13, Pad::DOWN),
    ] {
        let hit = ui.hit(xy(y), false);
        assert_eq!(hit, Some(Intent::Move(to)));
        let mut press = InputState::default();
        Controls::default().apply(&view, &mut press, hit);
        assert_eq!(press.buttons, key);
    }
    q.sort = Some(2);
    ui.update(&View::Challenges(q.clone()), 2, None);
    assert_eq!(ui.hit(xy(590.), false), None);
    for i in 0..5 {
        let y = 220. + 49. * i as f32;
        assert_eq!(ui.hit(xy(y), false), Some(Intent::Move(i)));
        // The bar alone reaches past the plates, over the dimmed list.
        let tone = |x: u32| ui.canvas.pixel(x, y as u32).unwrap().red();
        if i == 2 {
            assert_eq!([tone(840), tone(852)], [0; 2]);
        } else {
            assert!(tone(840) < 160 && tone(852) > 200, "{i}");
        }
    }
    q.sort = None;
    q.switching = true;
    q.keys.clear();
    ui.update(&View::Challenges(q), 3, None);
    assert_eq!(ui.hit(xy(220.), false), None);
}

#[test]
fn town_duplicate_labels_remain_distinct_destinations() {
    let mut ui = Ui::new(None, 1.6).unwrap();
    let view = View::Town(Town {
        area: 3,
        rows: vec!["???".into(); 8],
        row: 7,
        image: None,
        help: ["Select a destination.".into(), String::new()],
        keys: vec![Action(Pad::Y, "Menu"), Action(Pad::A, "OK")],
    });
    ui.update(&view, 1, None);
    for i in 0..8 {
        let xy = (1000. / 1280., (145. + 57. * i as f32) / 720.);
        assert_eq!(ui.hit(xy, false), Some(Intent::Move(i)));
    }
}

#[cfg(test)]
mod quest_tests {
    use super::*;

    #[test]
    fn a_quest_status_has_the_plate_of_the_lower_screen() {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        // The shadow of the plate falls on the column, and not on the bar.
        ui.rect([1100, 100, 160, 60], 0, 255);
        ui.bright_plate([1129, 105, 95, 38], true);
        assert_eq!(ui.canvas.pixel(1224, 130).unwrap().red(), 0);
        ui.bright_plate([1129, 105, 95, 38], false);
        assert_eq!(ui.canvas.pixel(1224, 130).unwrap().red(), 0x8c);
        let mut plate = |status, done| {
            ui.rect([1100, 100, 160, 60], 0xb5b2b5, 255);
            let row = crate::quest::QuestRow {
                id: 1,
                name: String::new(),
                new: false,
                icon: None,
                status,
                done,
            };
            ui.quest_row(&row, 100, false);
            [(1140, 109), (1140, 138), (1215, 138)].map(|(x, y)| {
                let p = ui.canvas.pixel(x, y).unwrap();
                [p.red(), p.green(), p.blue()]
            })
        };
        // A finished quest has only its word on the column.
        assert_eq!(plate("Done", true), [[0xb5, 0xb2, 0xb5]; 3]);
        assert_eq!(plate("Delivery", false)[0], [0x5a, 0x18, 0x84]);
        for status in ["Active", "Taken"] {
            let [top, left, right] = plate(status, false);
            assert!(top.iter().all(|v| *v > 200) && top[1] == 255);
            assert!(left[0] < 100 && left[1] == 255 && left[2] < 90);
            assert!(right[0] > left[0] + 50 && right[2] == left[2]);
        }
    }
}
