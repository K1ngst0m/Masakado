//! The app list retains the old order and lights the purchased line until
//! Burroughs publishes the newly unlocked options. Only mode 3 takes clicks.
use super::*;
use crate::pages::Apps;

/// The red edge of the raised row: the only thing that moves by itself.
fn edge(v: &Apps) -> Option<Box2> {
    match v.sort {
        Some(row) => Some([386, 209 + row as i32 * 54 + 52, 508, 6]),
        None if v.mode == 3 => Some([LEFT, 103 + v.row as i32 * 48 + 48, 1158 - LEFT, 6]),
        None => None,
    }
}

const SORTS: [&str; 4] = ["Type", "Obtained Points", "Obtained", "Alphabetic"];

/// Where the raised row starts.
const LEFT: i32 = 57;

/// Where the lower part of the upper screen goes, 163 lines down it, on a page
/// without a margin. The list stays as it is behind.
const SPEECH: Box2 = [9, 474, 1264, 243];

// The white of the game's speech box in its own pixels, and the plate with the
// name on it.
const BUBBLE: [(f32, f32); 8] = [
    (39., 180.5),
    (351., 180.5),
    (371.5, 185.5),
    (385.5, 219.),
    (379.5, 238.5),
    (19.5, 238.5),
    (13.5, 219.),
    (23., 193.),
];
const PLATE: [(f32, f32); 8] = [
    (50.5, 165.2),
    (183.5, 165.2),
    (185.7, 167.2),
    (185.7, 182.),
    (183.5, 183.8),
    (50.5, 183.8),
    (48.3, 182.),
    (48.3, 167.2),
];
// Below the line, where the tag comes. It is wider than the box.
fn tag(left: f32, top: f32) -> [(f32, f32); 4] {
    let edge = 385.5 - (top - 219.) * 6. / 19.5;
    [(left, top), (edge, top), (379.5, 238.5), (left, 238.5)]
}

fn outline(area: Box2, points: &[(f32, f32)]) -> tiny_skia::Path {
    let [x, y, w, h] = area.map(|v| v as f32);
    let mut path = tiny_skia::PathBuilder::new();
    for (i, (px, py)) in points.iter().enumerate() {
        let (px, py) = (x + px * w / 400., y + (py - 163.) * h / 77.);
        if i == 0 {
            path.move_to(px, py);
        } else {
            path.line_to(px, py);
        }
    }
    path.close();
    path.finish().unwrap()
}

/// How far the light of a purchase reaches: over a row and most of the next.
const GLOW: i32 = 67;

// The answers' band, from one side of the screen to the other: where each of
// its layers starts, how tall it is, its colour and its strength.
const BAND: [i32; 2] = [148, 304];
fn answer(row: usize) -> i32 {
    232 + 68 * row as i32
}
fn band(row: usize) -> [(i32, i32, u32, u8); 5] {
    let [top, height] = BAND;
    [
        (top, height, 0xfcfafc, 206),
        (top, 8, 0, 255),
        (top + height - 8, 8, 0, 255),
        (answer(row) + 68, 5, 0, 150),
        (answer(row), 68, 0, 255),
    ]
}

impl Ui {
    /// The speech box ends where the screen does, margin and all.
    pub(super) fn speech_box(&self) -> Box2 {
        let [x, y, w, h] = SPEECH;
        [x, y + (self.panel.plain.height() as i32 - 720) / 2, w, h]
    }

    /// Let the game's own speech box show through the page, and nothing of
    /// the scene around it. The page closes over it while it grows or fades,
    /// as the scene shows through it then.
    pub(super) fn app_speech(&mut self, v: &Apps) {
        let full = popup::Popups::TALK;
        let part = self.popups.talk.level(v.speaking, full) as f32 / full as f32;
        if part == 0. {
            return;
        }
        let zoom = self.canvas.zoom;
        let area = self.speech_box();
        let ink = |[r, g, b]: [u8; 3], blend_mode| {
            let mut paint = Paint {
                blend_mode,
                ..Default::default()
            };
            paint.set_color_rgba8(r, g, b, (part * 255.).round() as u8);
            paint
        };
        let rule = tiny_skia::FillRule::Winding;
        let over = tiny_skia::BlendMode::SourceOver;
        let clear = ink([0; 3], tiny_skia::BlendMode::DestinationOut);
        let (bubble, plate) = (outline(area, &BUBBLE), outline(area, &PLATE));
        let stroke = tiny_skia::Stroke {
            width: 14.,
            line_join: tiny_skia::LineJoin::Miter,
            ..Default::default()
        };
        for path in [&bubble, &plate] {
            self.shut_openings(path, part);
        }
        if let Some(rim) = bubble.stroke(&stroke, 1.) {
            self.shut_openings(&rim, part);
        }
        let (cw, ch) = (self.canvas.width(), self.canvas.height());
        let page = match &mut self.panel.full {
            Some(full) => full,
            None => &mut self.canvas.pixels,
        };
        let margin = [(page.width() - cw) / 2, (page.height() - ch) / 2].map(|v| v as f32);
        let at = Transform::from_scale(zoom, zoom).post_translate(margin[0], margin[1]);
        page.stroke_path(&bubble, &ink([22, 20, 20], over), &stroke, at, None);
        if !v.speaking {
            // The game's own is on its way out, so a plain one leaves instead.
            page.fill_path(&bubble, &ink([0xfa, 0xf8, 0xf8], over), rule, at, None);
            page.fill_path(&plate, &ink([0x1c, 0x1c, 0x1c], over), rule, at, None);
            return;
        }
        page.fill_path(&bubble, &clear, rule, at, None);
        page.fill_path(&plate, &clear, rule, at, None);
        if v.tagged {
            // With a soft edge, as the white is not the same all over.
            let mut white = ink([0xf0, 0xec, 0xea], over);
            for i in 0..=12 {
                let alpha = if i == 12 { part } else { part * 0.22 };
                white.set_color_rgba8(0xf0, 0xec, 0xea, (alpha * 255.) as u8);
                let i = i as f32;
                let tag = outline(area, &tag(341. + 1.5 * i, 219. + i / 3.));
                page.fill_path(&tag, &white, rule, at, None);
            }
        }
    }

    /// Light over the row just bought and those around it. It is added to what
    /// is there, so that black turns green and paper white.
    fn app_glow(&mut self, mid: i32, strength: u8) {
        const LIGHT: [f32; 3] = [107., 219., 33.];
        let (dst, grid) = self.canvas.parts();
        let [x, y, w, h] = grid.place([42, mid - GLOW, 1196, 2 * GLOW]);
        let (wide, high) = (dst.width() as i32, dst.height() as i32);
        let (left, right) = (x.clamp(0, wide), (x + w).clamp(0, wide));
        let stride = wide as usize * 4;
        for line in y.max(0)..(y + h).min(high) {
            let away = ((line - y) as f32 + 0.5) * 2. / h as f32 - 1.;
            let near = 1. - away.abs().powf(1.6);
            let add = LIGHT.map(|c| (c * near * f32::from(strength) / 255.).round() as u8);
            let row = &mut dst.data_mut()[line as usize * stride..][..stride];
            for px in row[left as usize * 4..right as usize * 4].chunks_exact_mut(4) {
                for (c, add) in px.iter_mut().zip(add) {
                    *c = c.saturating_add(add);
                }
                px[3] = px[3].max(px[0]).max(px[1]).max(px[2]);
            }
        }
    }

    /// The answers on a tall band the list shows through, as on the lower
    /// screen, with the keys between it and the speech box.
    fn app_question(&mut self, v: &Apps) {
        // Right above the speech box, wherever there is room for both.
        let down = (self.speech_box()[1] - 460).min(38);
        let full = popup::Popups::TALK;
        let live = v.confirm.is_some();
        // They take clicks before they can be seen.
        for i in 0..v.confirm.as_ref().map_or(0, |c| c.0.len()) {
            self.hits.push(([0, answer(i), 1280, 68], Intent::Move(i)));
        }
        let level = self.popups.ask.level(live, full);
        let part = level as f32 / full as f32;
        let last = self.popups.asked.clone();
        let Some((rows, row)) = v.confirm.clone().or(last).filter(|_| level > 0) else {
            return;
        };
        self.rect([42, 13, 1196, 659], 0, (33. * part) as u8);
        let hits = self.hits.len();
        self.popup(
            [0, BAND[0], 1280, 400],
            0.,
            |_| part,
            |ui| {
                for (y, h, color, alpha) in band(row) {
                    ui.rect([0, y, 1280, h], color, alpha);
                }
                for (i, label) in rows.iter().enumerate() {
                    let y = answer(i);
                    let ink = if i == row { 0x72e021 } else { 0 };
                    if i == row {
                        let home = [198, y + 15, 19, 38];
                        if live {
                            ui.arrow(home, destinations::Motion::Sways);
                        } else {
                            destinations::pointer(&mut ui.canvas, home);
                        }
                    }
                    ui.iv_text([262, y + 11, 940, 45], ink, label, 0.);
                }
                let keys = [
                    Action(Pad::R, "Hide text"),
                    Action(Pad::B, "Cancel"),
                    Action(Pad::A, "OK"),
                ];
                ui.every_key(&keys, 1238, 461 + down);
            },
        );
        if !live {
            self.hits.truncate(hits);
        }
    }

    /// A screen wider than the page has more of the band on either side.
    pub(super) fn app_sides(&mut self, v: &Apps) {
        let Some(full) = &mut self.panel.full else {
            return;
        };
        let margin = (full.width() - self.canvas.width()) / 2;
        if margin == 0 {
            return;
        }
        let (stride, side) = (full.width() as usize * 4, margin as usize * 4);
        let plain = self.panel.sized.data().chunks_exact(stride);
        for (to, from) in full.data_mut().chunks_exact_mut(stride).zip(plain) {
            to[..side].copy_from_slice(&from[..side]);
            to[stride - side..].copy_from_slice(&from[stride - side..]);
        }
        let most = popup::Popups::TALK;
        let level = self.popups.ask.level(v.confirm.is_some(), most);
        let answers = v.confirm.as_ref().or(self.popups.asked.as_ref());
        let Some(&(_, row)) = answers.filter(|_| level > 0) else {
            return;
        };
        let zoom = self.canvas.zoom;
        let above = ((full.height() - self.canvas.height()) / 2) as f32;
        let mut paint = Paint {
            anti_alias: false,
            ..Default::default()
        };
        for (y, h, color, alpha) in band(row) {
            let [_, r, g, b] = color.to_be_bytes();
            let alpha = u32::from(alpha) * level / most;
            paint.set_color_rgba8(r, g, b, alpha as u8);
            let [_, y, _, h] = place([0, y, 0, h], zoom).map(|v| v as f32);
            for x in [0, full.width() - margin] {
                if let Some(b) = Rect::from_xywh(x as f32, above + y, margin as f32, h) {
                    full.fill_rect(b, &paint, Transform::identity(), None);
                }
            }
        }
    }

    fn app_edge(&mut self, v: &Apps) {
        if let Some(area) = edge(v) {
            let glint = match v.sort {
                Some(_) => shop::Glint::SORT,
                None => shop::Glint::LIST,
            };
            self.lit_edge(area, glint);
        }
    }

    fn app_header(&mut self, points: u32) {
        self.page(glass::PAGE);
        self.rect([42, 13, 1196, 47], 0x777777, 255);
        self.rect([42, 13, 627, 47], 0, 255);
        for i in 0..24 {
            self.rect([669, 13 + i, i + 1, 47 - 2 * i], 0, 255);
        }
        self.iv_name([71, 22, 487, 31], 0xffaf00, "Burroughs App", 0.);
        self.iv_name([742, 23, 300, 29], 0x151515, "Remaining AP", 0.);
        self.iv_number([1045, 20, 164, 34], 0xffffff, &points.to_string(), 1.);
        self.rect([42, 60, 1196, 34], 0xffa000, 255);
        self.iv_text([164, 62, 400, 30], 0, "Name", 0.);
        self.iv_text([928, 62, 231, 30], 0, "Point Cost", 0.5);
    }

    /// True once the whole list is there.
    fn app_sort(&mut self, v: &Apps, row: usize) -> bool {
        let full = popup::Popups::SORT;
        let level = self.popups.menu.level(true, full);
        let settled = level == full;
        let level = level as f32;
        self.rect([42, 13, 1196, 580], 0, (152. * (level / 4.).min(1.)) as u8);
        let shown = |y: f32| popup::dropped(level, 209., 54., SORTS.len(), y);
        self.popup([380, 160, 520, 280], 0., shown, |ui| {
            // The bar comes when the last row is there.
            ui.sort_rows(settled.then_some(row));
        });
        if settled {
            self.app_edge(v);
        }
        settled
    }

    // With Back and OK among the keys, as on the lower screen.
    fn app_help(&mut self, help: &str, keys: &[Action]) {
        self.all_keys = true;
        self.camp_help(help, keys);
        self.all_keys = false;
    }

    fn sort_rows(&mut self, row: Option<usize>) {
        self.silver_paper([394, 164, 492, 270]);
        self.rect([394, 164, 492, 38], 0xffa000, 255);
        self.iv_text([394, 168, 492, 30], 0, "Sort", 0.5);
        for focus in [false, true] {
            for (i, label) in SORTS
                .iter()
                .enumerate()
                .filter(|(i, _)| (Some(*i) == row) == focus)
            {
                let y = 209 + i as i32 * 54;
                let b = if focus {
                    [386, y - 7, 508, 68]
                } else {
                    [400, y, 480, 54]
                };
                if focus {
                    self.raised_bar(b);
                } else {
                    self.rect([400, y + 53, 480, 1], 0x444444, 255);
                }
                let h = if focus { 36 } else { 31 };
                self.iv_text(
                    [404, y + (54 - h) / 2, 472, h],
                    if focus { 0xffffff } else { 0 },
                    label,
                    0.5,
                );
                self.hits.push((b, Intent::Move(i)));
            }
        }
    }

    pub(super) fn apps(&mut self, v: &Apps) {
        let active = v.mode == 3;
        let modal = matches!(v.mode, 4 | 7);
        let purchased = v.mode == 5;
        let step = 48;
        let start = v.start as usize;
        self.app_header(v.points);
        self.glass([42, 94, 1196, step * 10 + 19]);
        self.rules([85, 103, 1069], step, 10);
        let mut lit = None;
        for focus in [false, true] {
            for (i, a) in v
                .rows
                .iter()
                .enumerate()
                .filter(|(i, _)| (*i == v.row) == focus)
            {
                // The game moves its bar at once. Rows on their way in and out
                // stood beside their place for a moment.
                let chosen = focus && active;
                let lift = if chosen { 9 } else { 0 };
                let x = if chosen { LEFT } else { 92 };
                let mid = 103 + i as i32 * step + step / 2;
                let area = [x, mid - step / 2 - lift, 1158 - x, step + 2 * lift];
                let glow = self.app_flash.intensity;
                let flash = focus && purchased && glow != 0;
                let expensive = u32::from(a.cost) > v.points;
                if chosen {
                    self.raised_bar(area);
                }
                if flash {
                    lit = Some(mid);
                }
                // The red edge takes some of the bar's foot.
                let mid = if chosen { mid - 4 } else { mid };
                let icon = if chosen { 40 } else { 34 };
                if chosen {
                    let around = |by: i32| [x + 11 - by, mid - 20 - by, 40 + 2 * by, 40 + 2 * by];
                    self.cut(around(4), 0xffffff, 5);
                    self.cut(around(1), 0, 4);
                }
                self.art.sprite(
                    &mut self.canvas,
                    "icon",
                    1,
                    a.icon,
                    [x + if chosen { 11 } else { 8 }, mid - icon / 2, icon, icon],
                    1.,
                );
                let color = match (a.owned, expensive, chosen) {
                    (true, _, true) => 0x78e61c,
                    (true, _, _) => 0x007e08,
                    (_, true, true) => 0xa0a0a0,
                    (_, true, _) => 0x606060,
                    (_, _, true) => 0xffffff,
                    _ => 0,
                };
                let h = if chosen { 39 } else { 31 };
                let after = if chosen { 19 } else { 14 };
                self.iv_text([x + icon + after, mid - h / 2, 800, h], color, &a.name, 0.);
                let badge = 39;
                if a.owned {
                    self.cut([943, mid - badge / 2, 198, badge], 0x008000, 4);
                    self.iv_name([949, mid - 12, 186, 25], 0x70e01c, "Bought", 0.5);
                } else {
                    if !chosen {
                        self.rect([975, mid - badge / 2 + 3, 142, badge], 0x858585, 255);
                    }
                    self.rect(
                        [972, mid - badge / 2, 142, badge],
                        if chosen { 0 } else { 0x373737 },
                        255,
                    );
                    self.iv_number(
                        [982, mid - (badge - 6) / 2, 121, badge - 6],
                        if expensive { 0xff1212 } else { 0xffffff },
                        &a.cost.to_string(),
                        1.,
                    );
                }
                if active {
                    self.hits.push((area, Intent::Move(start + i)));
                }
            }
        }
        self.scroll_track(
            [1174, 114, 36, step * 10 - 21],
            start,
            v.rows.len(),
            v.count as usize,
        );
        if let Some(mid) = lit {
            self.app_glow(mid, self.app_flash.intensity);
        }
        if modal {
            self.app_help(&v.help.join("\n"), &[]);
            self.app_question(v);
            if v.confirm.is_none() {
                self.actions(&[Action(Pad::A, "Next")]);
            }
            return;
        }
        let help = v.help.join("\n");
        if let Some(row) = v.sort {
            let settled = self.app_sort(v, row);
            // The words about the app go before those about the order come.
            let help = if settled { help.as_str() } else { "" };
            self.app_help(help, &[Action(Pad::B, "Back"), Action(Pad::A, "OK")]);
        } else {
            self.app_edge(v);
            let keys = [
                Action(Pad::X, "Sort"),
                Action(Pad::B, "Back"),
                Action(Pad::A, "Buy"),
            ];
            let selected = &v.rows[v.row];
            let n = if !active {
                0
            } else if selected.owned || u32::from(selected.cost) > v.points {
                2
            } else {
                3
            };
            self.app_help(&help, &keys[..n]);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::App;
    use zakuro_core::services::hid::InputState;

    #[test]
    fn purchase_light_follows_display_ticks_and_expires_on_exit() {
        let mut fx = crate::motion::Flash::<4>::default();
        for (tick, level) in [0., 0.2, 0.4, 1., 0.5, 0.1, 0.].into_iter().enumerate() {
            fx.sample(tick as u64, Some(level));
            assert_eq!(fx.intensity, [0, 0, 0, 0, 0, 51, 102][tick]);
        }
        assert!(fx.sample(7, None));
        for tick in 8..12 {
            assert!(!fx.sample(tick, Some(0.)));
        }
    }

    #[test]
    fn the_light_of_a_purchase_is_added_to_three_rows() {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        ui.rect([0, 0, 640, 720], 0, 255);
        ui.rect([640, 0, 640, 720], 0xe7e7e7, 255);
        let at = |ui: &Ui, x: u32, y: i32| {
            let p = ui.canvas.pixel(x, y as u32).unwrap();
            [p.red(), p.green(), p.blue()]
        };
        ui.app_glow(300, 255);
        // As the lower screen has it on black and on its paper.
        for (v, k) in at(&ui, 300, 300).into_iter().zip([107, 219, 33]) {
            assert!(v.abs_diff(k) < 2);
        }
        assert_eq!(at(&ui, 900, 300), [255; 3]);
        let line = |y| at(&ui, 300, y)[1];
        assert!(line(300) > line(270) && line(270) > line(240) && line(240) > 0);
        assert!(line(260).abs_diff(line(339)) < 2);
        for y in [300 - GLOW - 1, 300 + GLOW] {
            assert_eq!(at(&ui, 300, y), [0; 3]);
            assert_eq!(at(&ui, 900, y), [0xe7; 3]);
        }
        // It stays on the page.
        assert_eq!(at(&ui, 41, 300), [0; 3]);
        assert_eq!(at(&ui, 1238, 300), [0xe7; 3]);
        let before = ui.canvas.data().to_vec();
        ui.app_glow(300, 0);
        assert!(ui.canvas.data() == &before[..]);
    }

    fn list() -> Apps {
        Apps {
            points: 66,
            start: 2,
            count: 12,
            mode: 3,
            speaking: false,
            tagged: false,
            sort: None,
            confirm: None,
            help: Default::default(),
            row: 9,
            rows: (0..10)
                .map(|i| App {
                    name: i.to_string(),
                    icon: 41,
                    owned: false,
                    cost: 20,
                })
                .collect(),
        }
    }

    #[test]
    fn the_bar_moves_at_once_and_only_its_light_goes_on() {
        // 5:3 has a margin outside the canvas.
        for aspect in [1.6, 5. / 3.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            let mut v = list();
            v.row = 4;
            let mut tick = 0;
            let mut run = |ui: &mut Ui, v: &Apps, ticks| {
                for _ in 0..ticks {
                    tick += 1;
                    ui.inspect(tick, &View::Apps(v.clone()), false, Pad::empty());
                    ui.update(&View::Apps(v.clone()), tick, None);
                }
            };
            run(&mut ui, &v, 40);
            v.row = 5;
            // All but the red edge is as it stays from the first tick on.
            let still = |ui: &Ui| {
                let [x, y, w, h] = edge(&list_at(5)).unwrap();
                let mut all = ui.canvas.data().to_vec();
                for y in y..y + h {
                    let at = (y * 1280 + x) as usize * 4;
                    all[at..at + w as usize * 4].fill(0);
                }
                all
            };
            run(&mut ui, &v, 1);
            let first = still(&ui);
            let light = ui.canvas.data().to_vec();
            run(&mut ui, &v, 30);
            assert!(still(&ui) == first);
            assert!(ui.canvas.data() != &light[..]);
            // It is sent on by itself, and shows on the page that is drawn.
            let offset = (ui.layer().height() - 720) / 2;
            let [_, y, _, h] = edge(&v).unwrap().map(|v| v as u32);
            let [[_, top, _, end]] = ui.damage.unwrap();
            assert_eq!([top, end], [y + offset, y + h + offset]);
        }
    }

    #[test]
    fn the_sort_list_unfolds_and_every_page_shows_the_way_back() {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        let mut v = list();
        let run = |ui: &mut Ui, v: &Apps, tick| {
            ui.animation[0] |= ui.popups.sample(&View::Apps(v.clone()), tick);
            ui.update(&View::Apps(v.clone()), tick, None);
            assert!(ui.hits.iter().any(|(_, i)| *i == Intent::Key(Pad::B)));
        };
        for tick in 1..40 {
            run(&mut ui, &v, tick);
        }
        (v.mode, v.sort) = (6, Some(0));
        // Beside the words, in each row but the one that is raised later.
        let tone = |ui: &Ui, row: u32| ui.canvas.pixel(420, 236 + row * 54).unwrap().red();
        let mut last = [0; 4];
        for tick in 40..=40 + u64::from(popup::Popups::SORT) {
            run(&mut ui, &v, tick);
            let now = [0, 1, 2, 3].map(|row| tone(&ui, row));
            if tick < 40 + u64::from(popup::Popups::SORT) {
                assert!(now[1] >= now[2] && now[2] >= now[3] || tick < 45);
                assert!(tick < 48 || now[0] > 150);
            }
            last = now;
        }
        assert_eq!(last[0], 0);
        assert!(last[1..].iter().all(|v| *v > 200));
        // It goes at once, and unfolds anew the next time.
        (v.mode, v.sort) = (3, None);
        run(&mut ui, &v, 60);
        assert!(tone(&ui, 3) > 200);
        (v.mode, v.sort) = (6, Some(0));
        run(&mut ui, &v, 61);
        run(&mut ui, &v, 62);
        assert!(tone(&ui, 0) > 0);
    }

    #[test]
    fn a_purchase_leaves_the_list_in_place_and_shows_only_the_speech_box() {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        let mut tick = 0;
        let mut run = |ui: &mut Ui, v: &Apps, ticks| {
            for _ in 0..ticks {
                tick += 1;
                let view = View::Apps(v.clone());
                ui.animation[0] |= ui.popups.sample(&view, tick);
                ui.update(&view, tick, None);
            }
        };
        let mut v = list();
        v.row = 1;
        v.mode = 5; // The same page with no row raised.
        run(&mut ui, &v, 60);
        let top = 454 * 1280 * 4;
        let list = ui.canvas.data()[..top].to_vec();
        v.mode = 4;
        run(&mut ui, &v, 1);
        // Nothing moves or clears before the box is there.
        assert!(ui.canvas.data()[..top] == list[..]);
        // The page starts 24 lines down, and the box is 38 lower for that.
        let alpha = |ui: &Ui, x: u32, y: u32| ui.layer().pixel(x, y + 62).unwrap().alpha();
        let covered = |ui: &Ui| ui.layer().pixels().iter().all(|p| p.alpha() == 255);
        assert!(covered(&ui));
        let empty = ui.layer().clone();
        v.speaking = true;
        run(&mut ui, &v, 4);
        assert!((1..255).contains(&alpha(&ui, 640, 600)));
        run(&mut ui, &v, 20);
        assert!(ui.canvas.data()[..top] == list[..]);
        assert_eq!(alpha(&ui, 640, 600), 0);
        // The name, and none of the scene beside or below the box.
        assert_eq!(alpha(&ui, 400, 490), 0);
        for (x, y) in [(20, 600), (1262, 600), (800, 490), (640, 702), (60, 500)] {
            assert_eq!(alpha(&ui, x, y), 255, "{x} {y}");
        }
        assert_eq!(alpha(&ui, 1170, 680), 0);
        v.tagged = true;
        v.confirm = Some((vec!["Purchase".into(), "Cancel".into()], 0));
        run(&mut ui, &v, 1);
        assert_eq!(alpha(&ui, 1170, 680), 255);
        // The answers fade in, but take clicks at once.
        assert_eq!(ui.hit((0.5, 265. / 720.), false), Some(Intent::Move(0)));
        let bar = |ui: &Ui| ui.canvas.pixel(1200, 265).unwrap().red();
        let before = bar(&ui);
        run(&mut ui, &v, 4);
        assert!((1..before).contains(&bar(&ui)));
        run(&mut ui, &v, 8);
        assert_eq!(bar(&ui), 0);
        for key in [Pad::A, Pad::B, Pad::R] {
            let b = ui.hits.iter().find(|h| h.1 == Intent::Key(key)).unwrap().0;
            // Clear of the band above and the speech box below.
            assert!(b[1] >= 452 && b[1] + b[3] <= 546, "{b:?}");
        }
        (v.confirm, v.speaking, v.tagged) = (None, false, false);
        run(&mut ui, &v, 3);
        assert!(bar(&ui) > 0 && ui.hits.is_empty());
        // The scene stays covered while the box leaves.
        assert!(covered(&ui));
        run(&mut ui, &v, 12);
        assert!(ui.layer().data() == empty.data());
    }

    #[test]
    fn the_answers_reach_both_sides_of_every_screen() {
        for (aspect, zoom) in [(16. / 9., 1.), (5. / 3., 1.875), (21. / 9., 1.5)] {
            let mut ui = Ui::new(None, aspect).unwrap();
            ui.density(zoom);
            let mut v = list();
            v.mode = 4;
            let run = |ui: &mut Ui, v: &Apps, ticks: std::ops::Range<u64>| {
                for tick in ticks {
                    let view = View::Apps(v.clone());
                    ui.animation[0] |= ui.popups.sample(&view, tick);
                    ui.update(&view, tick, None);
                }
            };
            run(&mut ui, &v, 1..30);
            let before = ui.layer().clone();
            v.confirm = Some((vec!["Purchase".into(), "Cancel".into()], 0));
            run(&mut ui, &v, 30..60);
            let page = ui.layer();
            let above = (page.height() - ui.canvas.height()) / 2;
            for (line, dark) in [(152., true), (200., false), (240., true), (400., false)] {
                let y = above + (line * zoom) as u32;
                for x in [0, page.width() - 1] {
                    let tone = page.pixel(x, y).unwrap().red();
                    assert!(if dark { tone == 0 } else { tone > 190 }, "{aspect} {line}");
                }
            }
            v.confirm = None;
            run(&mut ui, &v, 60..90);
            assert!(ui.layer().data() == before.data());
        }
    }

    #[test]
    fn the_speech_box_ends_at_the_bottom_of_every_screen() {
        for (aspect, zoom) in [(16. / 9., 1.), (5. / 3., 1.875), (1.6, 1.), (4. / 3., 1.5)] {
            let mut ui = Ui::new(None, aspect).unwrap();
            ui.density(zoom);
            let mut v = list();
            (v.mode, v.speaking) = (4, true);
            for tick in 1..=40 {
                let view = View::Apps(v.clone());
                ui.animation[0] |= ui.popups.sample(&view, tick);
                ui.update(&view, tick, None);
            }
            let page = ui.layer();
            let column = page.width() / 2;
            let up = |lines: f32| page.height() - 1 - (lines * zoom) as u32;
            let alpha = |y| page.pixel(column, y).unwrap().alpha();
            // The rim, whole, and the words' white above it.
            assert!((2..=6).all(|v| alpha(up(v as f32)) == 255), "{aspect}");
            assert_eq!(alpha(up(24.)), 0, "{aspect}");
        }
    }

    fn list_at(row: usize) -> Apps {
        Apps { row, ..list() }
    }

    #[test]
    fn list_and_prompt_never_share_a_target() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut v = list();
        let p = |x: f32, y: f32| (x / 1280., y / 720.);
        let row = p(180., 555.);
        let buy = p(1200., 695.);
        let yes = p(1010., 242.);
        ui.update(&View::Apps(v.clone()), 1, None);
        assert_eq!(ui.hit(row, false), Some(Intent::Move(11)));
        assert_eq!(ui.hit(buy, false), Some(Intent::Key(Pad::A)));
        v.mode = 4;
        ui.update(&View::Apps(v.clone()), 2, None);
        for point in [row, buy, yes] {
            assert_eq!(ui.hit(point, false), None);
        }
        v.confirm = Some((vec!["Purchase".into(), "Cancel".into()], 0));
        let prompt = View::Apps(v.clone());
        ui.update(&prompt, 3, None);
        // The wide prompt replaces the parent hit regions, including
        // the old left-hand list column and the option below the cursor.
        assert_eq!(ui.hit(p(200., 265.), false), Some(Intent::Move(0)));
        assert_eq!(ui.hit(p(200., 335.), false), Some(Intent::Move(1)));
        for point in [p(200., 131.), p(200., 377.), row, buy] {
            assert_eq!(ui.hit(point, false), None);
        }
        let mut input = InputState::default();
        crate::controls::Controls::default().apply(&prompt, &mut input, ui.hit(yes, false));
        assert_eq!(input.buttons, Pad::A);
        v.confirm = None;
        v.mode = 5;
        v.rows[9].owned = true;
        ui.update(&View::Apps(v.clone()), 4, None);
        assert!(ui.hits.is_empty());
        v.mode = 3;
        ui.update(&View::Apps(v.clone()), 5, None);
        assert!(!ui
            .hits
            .iter()
            .any(|(_, intent)| *intent == Intent::Key(Pad::A)));
        v.rows[9].owned = false;
        v.points = 16;
        ui.update(&View::Apps(v.clone()), 6, None);
        assert!(!ui
            .hits
            .iter()
            .any(|(_, intent)| *intent == Intent::Key(Pad::A)));
        v.mode = 6;
        v.sort = Some(3);
        ui.update(&View::Apps(v), 7, None);
        for point in [row, p(250., 236.)] {
            assert_eq!(ui.hit(point, false), None);
        }
        // OK takes the place of Buy.
        assert_eq!(ui.hit(buy, false), Some(Intent::Key(Pad::A)));
        assert_eq!(ui.hit(p(648., 236.), false), Some(Intent::Move(0)));
        assert_eq!(ui.hit(p(648., 393.), false), Some(Intent::Move(3)));
    }
}
