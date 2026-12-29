use super::*;
use crate::{quest::Challenges, town::Town};
use tiny_skia::{FillRule, Paint, PathBuilder, Transform};

/// The lower screen's green, for the selected row and its pointer.
pub(super) const GREEN: u32 = 0x73df21;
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

/// Guest pixels the pointer has moved right. It goes there and back in
/// fourteen display ticks.
fn sway(tick: u64) -> i32 {
    [0, 0, 0, 1, 2, 2, 1][(tick % 14) as usize / 2]
}

// The lower screen's pointer: a dark arrow with a bright edge, six guest
// pixels by twelve.
pub(super) fn pointer(dst: &mut impl Surface, bounds: Box2) {
    let (dst, grid) = dst.parts();
    let [x, y, w, h] = grid.line(bounds).map(|v| v as f32);
    let edge = [(0., 0.), (1., 0.), (6., 5.), (6., 7.), (1., 12.), (0., 12.)];
    let middle = [(1., 2.), (5., 5.5), (5., 6.5), (1., 10.)];
    for (points, [r, g, b]) in [(&edge[..], EDGE), (&middle[..], MIDDLE)] {
        let mut path = PathBuilder::new();
        path.move_to(x + points[0].0 * w / 6., y + points[0].1 * h / 12.);
        for (px, py) in &points[1..] {
            path.line_to(x + px * w / 6., y + py * h / 12.);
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
fn the_pointer_sways_and_repaints_alone() {
    let step: Vec<_> = (0..14).step_by(2).map(sway).collect();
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
    pub(super) fn arrow(&mut self, home: Box2) {
        let sway = sway(self.tick);
        let [x, y, w, h] = home;
        let right = (sway * w + 3) / 6;
        pointer(&mut self.canvas, [x + right, y, w, h]);
        // A menu on its way in or out is repainted whole.
        if self.canvas.shift == [0; 2] && self.still.is_none() {
            self.arrow = Some((home, sway));
        }
    }
    /// Move the pointer alone, on a page that otherwise rests.
    pub(super) fn step_arrow(&mut self) {
        let Some((home, _)) = self.arrow.filter(|a| a.1 != sway(self.tick)) else {
            return;
        };
        let [x, y, w, h] = home;
        let patch = [x - 1, y - 1, w + w / 3 + 3, h + 2];
        self.rect(patch, 0, 255);
        self.arrow(home);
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
            self.arrow(pointed);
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
        self.actions_at(&v.keys, 1252, 38);
        let n = v.rows.len() as i32;
        let h = step * n;
        self.frame_page([0, 104, 1280, 480]);
        // The rows appear from the top down, then the view comes in.
        let level = self.popups.opened(popup::Kind::Town) as f32;
        let shown = |y: f32| {
            let row = ((y - 118.) / step as f32).floor().clamp(0., (n - 1) as f32);
            ((level - row.min(8.)) / 6.).clamp(0., 1.)
        };
        self.popup([790, 104, 490, h + 24], 0., shown, |ui| {
            ui.rect([808, 112, 448, h + 12], INK, 243);
            for (i, name) in v.rows.iter().enumerate() {
                let b = [814, 118 + step * i as i32, 436, step];
                ui.menu_row(b, name, i, [i == v.row, true], Look::Green);
            }
        });
        let part = ((level - 4.) / 10.).clamp(0., 1.);
        self.slide_in([20, 200, 0, 380], part, |ui| ui.town_view(v));
    }
    fn town_view(&mut self, v: &Town) {
        if let Some(id) = v.image {
            if self.previews.get(&id).is_some_and(Option::is_some) {
                self.rect([31, 212, 416, 256], INK, 235);
                self.rect([36, 217, 406, 246], PAPER, 255);
                if let Some(Some(image)) = self.previews.get(&id) {
                    crate::iv_art::blit(&mut self.canvas, image, [39, 220, 400, 240], 1.);
                }
            }
        }
        self.travel_help([32, 478, 520, 88], &v.help);
    }
    fn quest_body(&mut self, body: &[Vec<(String, bool)>]) {
        let mut px = (290. / body.len().max(1) as f32).clamp(20., 34.);
        let width = |s: &str| {
            let font = self.font.as_scaled(32.);
            s.chars()
                .map(|ch| font.h_advance(font.glyph_id(ch)))
                .sum::<f32>()
        };
        for line in body {
            let w = line.iter().map(|(s, _)| width(s)).sum::<f32>();
            px = px.min(734. * 32. / w.max(1.));
        }
        let line_height = (px * 1.17).min(326. / body.len().max(1) as f32).round() as i32;
        for (i, line) in body.iter().enumerate() {
            let mut x = 47.;
            let y = 213 + i as i32 * line_height;
            for (text, red) in line {
                let font = self.font.as_scaled(px);
                let w = text
                    .chars()
                    .map(|ch| font.h_advance(font.glyph_id(ch)))
                    .sum::<f32>();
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
    pub(super) fn challenges(&mut self, v: &Challenges) {
        self.canvas
            .data_mut()
            .copy_from_slice(self.panel.backdrop.data());
        let selected = &v.rows[v.row];
        let sheet = &v.sheet;
        self.silver_paper([28, 36, 778, 587]);
        self.rect([28, 36, 778, 53], 0x08090b, 255);
        self.align([42, 36, 537, 53], PAPER, 36., &selected.name, 0.);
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
                [580 + i as i32 * 27, 50, 25, 25],
                1.,
            );
        }
        self.rect([28, 89, 778, 43], 0x28282b, 255);
        self.rect([28, 89, 382, 43], 0xffa000, 255);
        for i in 0..21 {
            self.rect([410, 89 + i, 21 - i, 43 - i * 2], 0xffa000, 255);
        }
        self.text([35, 89, 98, 43], INK, 25., "Client");
        self.align([132, 89, 271, 43], INK, 29., &sheet.client, 0.);
        self.text([433, 89, 109, 43], GOLD, 25., "Reward");
        self.align([542, 89, 252, 43], PAPER, 28., &sheet.reward, 0.);
        self.rect([28, 132, 778, 72], PAPER, 244);
        self.rect([28, 132, 111, 72], 0x343031, 255);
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
        self.rect([28, 201, 778, 4], INK, 255);
        self.quest_body(&sheet.body);
        if selected.done || selected.status == "Taken" {
            self.art.sprite(
                &mut self.canvas,
                "quest",
                0,
                if selected.done { 43 } else { 42 },
                [563, 535, 222, 81],
                0.83,
            );
        }
        self.align([42, 551, 500, 50], INK, 29., &sheet.tally, 0.);
        self.rect([28, 621, 778, 3], 0xffa000, 255);
        self.rect([825, 36, 428, 53], INK, 255);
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
        self.silver_paper([825, 123, 428, 501]);
        self.rect([1127, 125, 99, 494], 0x444444, 60);
        for i in 1..10 {
            self.rect([832, 127 + i * step, 394, 2], 0xffffff, 237);
            self.rect([832, 129 + i * step, 394, 1], 0, 77);
        }
        self.scroll_track([1227, 132, 24, 481], v.start, 10, v.total);
        for raised in [false, true] {
            for i in (0..v.rows.len()).filter(|i| (*i == v.row && v.sort.is_none()) == raised) {
                let y = 128 + i as i32 * step;
                let lift = if v.sort.is_some() {
                    0
                } else {
                    (self.motion.lift(v.start + i) * 5.).round() as i32
                };
                let x = 831 - 2 * lift;
                let area = [x, y - lift, 1226 - x, step + 2 * lift];
                if raised {
                    self.rect(area, 0, 255);
                    self.rect([x, y + step + lift - 3, 1226 - x, 3], 0xc60000, 255);
                }
                if !v.switching && v.sort.is_none() {
                    self.hits.push((area, Intent::Move(v.start + i)));
                }
            }
        }
        // The selected paper grows five pixels both ways. Paint all row
        // backgrounds first and keep neighbouring ink in the inner 39 px.
        // Each icon and flag belongs to the same record as its title.
        for (i, r) in v.rows.iter().enumerate() {
            let raised = i == v.row && v.sort.is_none();
            let y = 128 + i as i32 * step;
            if let Some(icon) = r.icon {
                let bounds = if r.new {
                    [841, y + 22, 22, 22]
                } else {
                    [839, y + 11, 26, 26]
                };
                self.rect(bounds, 0, 248);
                self.art
                    .sprite(&mut self.canvas, "icon", 1, icon, bounds, 1.);
            }
            if r.new {
                self.art
                    .sprite(&mut self.canvas, "quest", 0, 151, [828, y + 6, 50, 15], 1.);
                self.art
                    .sprite(&mut self.canvas, "quest", 0, 150, [830, y + 7, 40, 13], 1.);
            }
            let left = 884;
            let width = 1124 - left;
            let color = if !raised {
                0
            } else if r.status == "Taken" {
                0x91ff16
            } else {
                0xffffff
            };
            if r.name.len() > 20 && r.name.contains(' ') {
                let at = r
                    .name
                    .match_indices(' ')
                    .min_by_key(|(k, _)| k.abs_diff(r.name.len() / 2))
                    .unwrap()
                    .0;
                let (a, b) = r.name.split_at(at);
                let (top, height) = if raised { (2, 22) } else { (5, 19) };
                for (j, text) in [a, b.trim()].into_iter().enumerate() {
                    self.iv_name(
                        [left, y + top + j as i32 * height, width, height],
                        color,
                        text,
                        0.,
                    );
                }
            } else {
                self.iv_name(
                    [left, y + 12, width, if raised { 25 } else { 22 }],
                    color,
                    &r.name,
                    0.,
                );
            }
            let (plate, stamp) = match r.status {
                "Delivery" => (0x78208a, 144),
                "On Hold" => (0xb11d08, 146),
                "Taken" => (0x67f551, 143),
                "Active" => (0x67f551, 142),
                "Done" => (0x363536, 147),
                _ => continue,
            };
            self.rect([1130, y + 11, 93, 27], plate, 250);
            self.art.sprite(
                &mut self.canvas,
                "partypanel",
                2,
                1,
                [1130, y + 11, 93, 27],
                0.18,
            );
            self.art.sprite(
                &mut self.canvas,
                "quest",
                0,
                stamp,
                [1130, y + 13, 93, 23],
                1.,
            );
        }
        if let Some(row) = v.sort {
            self.rect([815, 29, 447, 596], INK, 163);
            self.rect([864, 155, 347, 42], 0xffa000, 255);
            self.text([864, 155, 347, 42], INK, 29., "Sort");
            for (i, label) in ["Time", "Type", "Difficulty", "Incomplete", "Repeatable"]
                .iter()
                .enumerate()
            {
                self.destination(
                    [864, 197 + i as i32 * 49, 347, 49],
                    label,
                    i,
                    i == row,
                    true,
                );
            }
            self.travel_help([28, 629, 778, 82], &v.help);
        } else {
            let tab = match (v.main, sheet.brief) {
                (_, false) => "Info",
                (true, true) => "Note",
                (false, true) => "Brief",
            };
            self.rect([28, 624, 125, 38], 0x91ef40, 255);
            self.text([28, 624, 125, 38], INK, 26., tab);
            if !v.switching && v.help.iter().any(|s| !s.is_empty()) {
                self.travel_help([163, 632, 534, 72], &v.help);
            }
        }
        self.actions_at(&v.keys, 1253, 652);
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
    assert_eq!(ui.hit(xy(220.), false), Some(Intent::Move(0)));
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
