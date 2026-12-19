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
    pub canvas: Pixmap,
    font: FontArc,
    hits: Vec<(Box2, Intent)>,
    previous: View,
    pub revision: u64,
    gamepad: bool,
}
impl Ui {
    pub fn new() -> Result<Self> {
        Ok(Self {
            canvas: Pixmap::new(1280, 720).unwrap(),
            font: FontArc::try_from_slice(include_bytes!("../assets/NotoSans-SemiBold.ttf"))?,
            hits: Vec::new(),
            previous: View::Hidden,
            revision: 1,
            gamepad: false,
        })
    }
    pub fn hit(&self, (x, y): (f32, f32)) -> Option<Intent> {
        let (x, y) = (x * 1280., y * 720.);
        self.hits
            .iter()
            .rev()
            .find(|([l, t, w, h], _)| {
                (*l as f32..(l + w) as f32).contains(&x) && (*t as f32..(t + h) as f32).contains(&y)
            })
            .map(|v| v.1)
    }
    fn rect(&mut self, [x, y, w, h]: Box2, c: u32, a: u8) {
        let [_, r, g, b] = c.to_be_bytes();
        let mut p = Paint::default();
        p.set_color_rgba8(r, g, b, a);
        self.canvas.fill_rect(
            Rect::from_xywh(x as f32, y as f32, w as f32, h as f32).unwrap(),
            &p,
            Transform::identity(),
            None,
        );
    }
    fn text(&mut self, [x, y, w, h]: Box2, c: u32, px: f32, s: &str) {
        let font = self.font.as_scaled(px);
        let width = s
            .chars()
            .map(|ch| font.h_advance(font.glyph_id(ch)))
            .sum::<f32>();
        if width <= 0. {
            return;
        }
        let ratio = ((w - 12) as f32 / width).min(1.);
        let font = self.font.as_scaled(px * ratio);
        let mut cursor = x as f32 + (w as f32 - width * ratio) * 0.5;
        let baseline = y as f32 + (h as f32 + font.ascent() + font.descent()) * 0.5;
        let col = c.to_be_bytes();
        let dst = self.canvas.data_mut();
        for ch in s.chars() {
            let mut glyph = font.scaled_glyph(ch);
            glyph.position = point(cursor, baseline);
            cursor += font.h_advance(glyph.id);
            if let Some(g) = font.outline_glyph(glyph) {
                let origin = g.px_bounds().min;
                g.draw(|xx, yy, coverage| {
                    let (x, y) = (origin.x as i32 + xx as i32, origin.y as i32 + yy as i32);
                    if !(0..1280).contains(&x) || !(0..720).contains(&y) {
                        return;
                    }
                    let off = (y * 1280 + x) as usize * 4;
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
    fn row(&mut self, b: Box2, label: &str, active: bool, size: f32, link: Option<Intent>) {
        self.rect(
            b,
            if active { LIME } else { 0x172024 },
            if active { 255 } else { 235 },
        );
        self.text(b, if active { INK } else { PAPER }, size, label);
        if let Some(i) = link {
            self.hits.push((b, i))
        }
    }
    fn key(&self, p: Pad) -> &'static str {
        match p {
            Pad::A => {
                if self.gamepad {
                    "A"
                } else {
                    "Enter"
                }
            }
            Pad::B => {
                if self.gamepad {
                    "B"
                } else {
                    "Esc"
                }
            }
            Pad::X => "X",
            Pad::Y => "Y",
            Pad::L => {
                if self.gamepad {
                    "LB"
                } else {
                    "Q"
                }
            }
            Pad::R => {
                if self.gamepad {
                    "RB"
                } else {
                    "E"
                }
            }
            _ => "",
        }
    }
    fn party(&mut self, members: &[(usize, crate::pages::Hero)], y: i32, active: usize) {
        for (index, h) in members {
            let x = 40 + *index as i32 * 301;
            self.rect(
                [x, y, 295, 118],
                if *index == active { 0x233e33 } else { INK },
                238,
            );
            self.rect(
                [x, y, 295, 3],
                if *index == active { LIME } else { GOLD },
                255,
            );
            self.text([x + 5, y + 5, 196, 41], PAPER, 32., &h.name);
            self.text(
                [x + 201, y + 5, 87, 41],
                GOLD,
                25.,
                &format!("Lv. {}", h.level),
            );
            for (idx, (label, n, max, color)) in [
                ("HP", h.hp, h.max_hp, LIME),
                ("MP", h.mp, h.max_mp, 0x84dffc),
            ]
            .into_iter()
            .enumerate()
            {
                let top = y + 45 + idx as i32 * 33;
                self.text([x + 4, top, 51, 31], color, 25., label);
                self.rect([x + 58, top + 11, 103, 9], 0x43505c, 255);
                let width = 103 * n as i32 / max.max(1) as i32;
                if width > 0 {
                    self.rect([x + 58, top + 11, width, 9], color, 255);
                }
                self.text([x + 163, top, 132, 31], PAPER, 26., &format!("{n} / {max}"));
            }
        }
    }
    fn rail(
        &mut self,
        labels: &[String],
        row: usize,
        y: i32,
        intent: fn(usize) -> Intent,
        enabled: bool,
    ) {
        let step = 1200 / labels.len() as i32;
        for (n, label) in labels.iter().enumerate() {
            self.row(
                [40 + step * n as i32, y, step - 5, 68],
                label,
                row == n,
                34.,
                enabled.then_some(intent(n)),
            );
        }
    }
    fn actions(&mut self, a: &[Action]) {
        // Leave the map-entry caption across the top edge unobscured.
        let field = a
            .iter()
            .any(|Action(_, text)| matches!(*text, "Camera" | "Attack" | "Menu"));
        self.actions_at(a, 1252, if field { 72 } else { 20 });
    }
    fn actions_at(&mut self, a: &[Action], mut right: i32, y: i32) {
        for Action(key, label) in a.iter().rev() {
            let w = if label.len() > 9 { 221 } else { 181 };
            let x = right - w;
            self.rect([x, y, w, 46], INK, 225);
            self.rect([x + 5, y + 5, 56, 36], 0x384344, 255);
            self.text([x + 5, y + 5, 56, 36], LIME, 23., self.key(*key));
            self.text([x + 61, y, w - 61, 46], PAPER, 26., label);
            self.hits.push(([x, y, w, 46], Intent::Key(*key)));
            right = x - 5;
        }
    }
    pub fn update(&mut self, view: &View, pad: bool) {
        if self.previous == *view && self.gamepad == pad {
            return;
        }
        self.previous = view.clone();
        self.gamepad = pad;
        self.revision += 1;
        self.canvas.data_mut().fill(0);
        self.hits.clear();
        match view {
            View::Files {
                slots,
                row,
                saving,
                empty,
            } => {
                // Keep the status preview on the left and put the two files over the model.
                self.rect([688, 162, 554, 392], INK, 241);
                self.text(
                    [704, 163, 522, 54],
                    GOLD,
                    36.,
                    if *saving { "Save" } else { "Load" },
                );
                for (i, slot) in slots.iter().enumerate() {
                    let y = 222 + 154 * i as i32;
                    let active = i == *row;
                    let b = [702, y, 526, 146];
                    self.rect(b, if active { 0x294032 } else { 0x1b2329 }, 255);
                    self.rect([702, y, 5, 146], if active { LIME } else { 0x47575e }, 255);
                    self.text(
                        [708, y, 72, 52],
                        if active { LIME } else { PAPER },
                        30.,
                        &format!("{:02}", i + 1),
                    );
                    if let Some(slot) = slot {
                        self.text([778, y, 282, 52], PAPER, 36., &slot.name);
                        self.text(
                            [1060, y, 156, 52],
                            GOLD,
                            29.,
                            &format!("Lv. {}", slot.level),
                        );
                        self.text([720, y + 50, 496, 43], PAPER, 28., &slot.place);
                        let t = slot.seconds;
                        self.text(
                            [720, y + 93, 496, 43],
                            0xacc9ca,
                            27.,
                            &format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60),
                        );
                    } else {
                        self.text([778, y, 376, 146], PAPER, 32., empty)
                    }
                    self.hits.push((b, Intent::Files(i)));
                }
                self.actions_at(&[Action(Pad::B, "Back"), Action(Pad::A, "OK")], 1220, 574);
            }
            View::Camp {
                members,
                labels,
                row,
                help,
                ..
            } => {
                self.party(members, 350, usize::MAX);
                self.rail(labels, *row, 490, Intent::Camp, true);
                self.rect([40, 577, 1200, 59], INK, 238);
                self.text([50, 577, 1180, 59], PAPER, 31., help);
                self.actions_at(
                    &[
                        Action(Pad::Y, "Zoom"),
                        Action(Pad::B, "Back"),
                        Action(Pad::A, "OK"),
                    ],
                    1238,
                    648,
                );
            }
            View::Apps(v) => {
                let locked = v.mode == 4;
                let active = v.mode == 3;
                let left = if v.sort.is_some() { 65 } else { 292 };
                let n = if locked { 1 } else { v.rows.len() };
                self.rect([left, 38, 696, 72 + n as i32 * 45], INK, 245);
                self.text([left + 9, 42, 311, 54], GOLD, 37., "Burroughs App");
                self.text(
                    [left + 318, 42, 171, 54],
                    PAPER,
                    27.,
                    &format!("{} / {}", v.start + v.row as u32 + 1, v.count),
                );
                self.text(
                    [left + 480, 42, 199, 54],
                    LIME,
                    33.,
                    &format!("{} AP", v.points),
                );
                for (i, (name, detail)) in v.rows.iter().enumerate() {
                    if locked && i != v.row {
                        continue;
                    }
                    let y = 100 + if locked { 0 } else { i as i32 * 45 };
                    let on = active && i == v.row;
                    let area = [left + 10, y, 676, 42];
                    self.rect(area, if on { LIME } else { 0x18252c }, 255);
                    self.text(
                        [left + 14, y, 465, 42],
                        if on { INK } else { PAPER },
                        31.,
                        name,
                    );
                    self.text(
                        [left + 497, y, 180, 42],
                        if on {
                            INK
                        } else if detail == "Bought" {
                            LIME
                        } else {
                            GOLD
                        },
                        28.,
                        detail,
                    );
                    if active {
                        self.hits.push((area, Intent::Move(i)))
                    }
                }
                if let Some(selected) = v.sort {
                    self.rect([792, 80, 424, 284], INK, 246);
                    self.text([800, 82, 408, 57], GOLD, 33., "Sort");
                    for (i, label) in ["Type", "Obtained Points", "Obtained", "Alphabetic"]
                        .iter()
                        .enumerate()
                    {
                        self.row(
                            [802, 143 + 54 * i as i32, 404, 50],
                            label,
                            i == selected,
                            30.,
                            Some(Intent::Move(i)),
                        );
                    }
                }
                if !locked {
                    self.rect([113, 570, 1054, 77], INK, 241);
                    for (i, line) in v.help.iter().enumerate() {
                        self.text([124, 571 + 36 * i as i32, 1032, 36], PAPER, 30., line);
                    }
                    if active {
                        self.actions_at(
                            &[
                                Action(Pad::X, "Sort"),
                                Action(Pad::B, "Back"),
                                Action(Pad::A, "Buy"),
                            ],
                            1167,
                            656,
                        )
                    } else if v.sort.is_some() {
                        self.actions_at(&[Action(Pad::B, "Back"), Action(Pad::A, "OK")], 1167, 656)
                    }
                }
            }
            View::Lesson(v) => {
                for (x, name, skills, selected, enabled) in [
                    (49, &v.pupil, &v.staged, v.dest, v.phase == 3),
                    (762, &v.teacher, &v.offered, v.source, v.phase == 2),
                ] {
                    if skills.is_empty() {
                        continue;
                    }
                    self.rect([x, 27, 469, 64 + 44 * skills.len() as i32], INK, 244);
                    self.text([x + 6, 30, 457, 50], GOLD, 36., name);
                    for (i, skill) in skills.iter().enumerate() {
                        let area = [x + 8, 83 + 44 * i as i32, 453, 41];
                        let active = i == selected && (enabled || v.phase == 4);
                        self.row(area, skill, active, 30., enabled.then_some(Intent::Move(i)));
                        if v.phase == 3 && x == 762 && i == selected {
                            self.rect([x + 8, area[1], 8, 41], LIME, 255)
                        }
                    }
                }
                self.actions_at(&v.keys, 1231, 452);
            }
            View::Battle(b) => {
                let y = if b.commands.is_empty() { 398 } else { 505 };
                if let Some(target) = b.target {
                    let x = 40 + target as i32 * 301;
                    self.rect([x - 3, y - 4, 301, 126], LIME, 255);
                    self.rect([x - 3, y - 47, 301, 44], LIME, 255);
                    self.text([x, y - 47, 295, 44], INK, 32., "Target");
                    for (index, _) in &b.members {
                        self.hits.push((
                            [40 + *index as i32 * 301, y, 295, 118],
                            Intent::Ally(*index),
                        ))
                    }
                }
                self.party(&b.members, y, b.target.unwrap_or(b.actor));
                for (index, hit) in b.hits.iter().enumerate() {
                    if *hit == 0 {
                        continue;
                    }
                    let area = [96 + index as i32 * 301, y - 66, 180, 62];
                    self.rect(area, INK, 244);
                    self.text(
                        area,
                        if *hit < 0 { 0xff8866 } else { LIME },
                        54.,
                        &format!("{hit:+}"),
                    );
                }
                if !b.commands.is_empty() {
                    self.rail(&b.commands, b.row, 635, Intent::Battle, b.mode == 1);
                    let start = b.selected / 6 * 6;
                    let rows = b.list.iter().enumerate().skip(start).take(6);
                    let top = 494 - rows.len() as i32 * 54;
                    for (i, label) in rows {
                        self.row(
                            [40, top + 54 * (i - start) as i32, 388, 51],
                            label,
                            i == b.selected,
                            32.,
                            Some(Intent::Move(i)),
                        );
                    }
                    self.actions_at(&b.keys, 1238, 441);
                } else if matches!(b.mode, 19 | 34) {
                    if let Some(label) = b.list.get(b.selected) {
                        self.row([40, 532, 395, 55], label, false, 32., None);
                    }
                    self.actions_at(&b.keys, 1238, 538);
                }
            }
            View::ResultNext => self.actions_at(&[Action(Pad::A, "Next")], 1240, 417),
            View::Level(v) => {
                self.rect([770, 76, 484, 539], INK, 243);
                self.text(
                    [779, 82, 460, 60],
                    GOLD,
                    37.,
                    &format!("Remaining     {} / {}", v.left, v.total),
                );
                for (idx, stat) in [
                    "Strength",
                    "Dexterity",
                    "Magic",
                    "Agility",
                    "Luck",
                    "HP",
                    "MP",
                ]
                .iter()
                .enumerate()
                {
                    let y = 151 + idx as i32 * 63;
                    let on = idx == v.row && v.phase == 3;
                    if on {
                        self.rect([784, y, 456, 56], 0x385537, 255);
                    }
                    self.text([788, y, 201, 56], PAPER, 31., stat);
                    self.text([990, y, 78, 56], PAPER, 29., &v.old[idx].to_string());
                    self.text(
                        [1080, y, 126, 56],
                        if v.old[idx] != v.new[idx] {
                            LIME
                        } else {
                            PAPER
                        },
                        32.,
                        &format!("< {} >", v.new[idx]),
                    );
                    if on {
                        self.hits.push(([1078, y, 58, 56], Intent::Key(Pad::LEFT)));
                        self.hits.push(([1142, y, 78, 56], Intent::Key(Pad::RIGHT)));
                    }
                }
                if v.phase == 3 {
                    self.actions_at(
                        &[
                            Action(Pad::X, "Equal"),
                            Action(Pad::B, "Reset"),
                            Action(Pad::A, if v.left == 0 { "OK" } else { "Allot" }),
                        ],
                        1250,
                        642,
                    )
                } else {
                    self.actions_at(&[Action(Pad::A, "Next")], 1250, 642)
                }
            }
            View::Hidden => (),
            View::Actions(a) => self.actions(a),
            View::Engage(phase) => {
                let active = *phase == 1;
                let b = [452, 389, 376, 94];
                let label = match phase {
                    1 => "Engage",
                    2 | 3 | 4 => "Engaging...",
                    _ => "Engaged",
                };
                self.rect([448, 385, 384, 102], INK, 245);
                self.rect([448, 383, 384, 2], GOLD, 255);
                if active {
                    self.rect([470, 414, 86, 44], LIME, 255);
                    self.text([470, 414, 86, 44], INK, 31., self.key(Pad::A));
                    self.text([556, 389, 250, 94], PAPER, 48., label);
                    self.hits.push((b, Intent::Engage));
                } else {
                    self.text(b, LIME, 44., label);
                }
            }
            View::Choice { rows, row } => {
                let step = (420 / rows.len() as i32).min(55);
                let y = 515 - step * rows.len() as i32;
                let w = if rows.iter().any(|s| s.len() > 22) {
                    810
                } else {
                    446
                };
                let l = (1280 - w) / 2;
                self.rect([l - 8, y - 8, w + 16, 526 - y], INK, 240);
                self.rect([l - 8, y - 9, w + 16, 2], GOLD, 255);
                for (n, label) in rows.iter().enumerate() {
                    self.row(
                        [l, y + n as i32 * step, w, step - 3],
                        label,
                        n == *row,
                        33.,
                        Some(Intent::Choice(n)),
                    );
                }
            }
            View::Title {
                row,
                rows,
                help,
                audio,
            } => {
                if !*audio {
                    self.rect([0, 566, 1280, 154], INK, 232);
                    self.rect([0, 566, 1280, 2], GOLD, 255);
                    for (i, label) in rows.iter().enumerate() {
                        self.row(
                            [46 + i as i32 * 298, 587, 292, 68],
                            label,
                            *row == i,
                            34.,
                            Some(Intent::Title(i)),
                        );
                    }
                    self.text([22, 658, 1236, 57], PAPER, 29., help);
                    return;
                }
                let y = 641 - rows.len() as i32 * 51;
                self.rect([406, y - 9, 468, 647 - y + 9], INK, 223);
                self.rect([406, y - 10, 468, 2], GOLD, 255);
                for (i, label) in rows.iter().enumerate() {
                    let b = [414, y + i as i32 * 51, 452, 48];
                    self.row(
                        b,
                        label,
                        *row == i,
                        34.,
                        (!audio).then_some(Intent::Title(i)),
                    );
                }
                self.rect([0, 663, 1280, 57], INK, 232);
                self.text([22, 663, 1236, 57], PAPER, 29., help);
            }
            View::Name { phase: 4, .. } => {
                self.actions(&[Action(Pad::B, "Cancel"), Action(Pad::A, "OK")])
            }
            View::Name { keys, row, phase } => {
                self.rect([0, 346, 1280, 374], INK, 255);
                self.rect([100, 344, 1080, 2], GOLD, 255);
                for (i, label) in keys.iter().enumerate() {
                    let j = i as i32;
                    let b = if i < 90 {
                        [
                            119 + j % 15 * 68 + (j % 15) / 5 * 13,
                            358 + j / 15 * 46,
                            64,
                            42,
                        ]
                    } else {
                        [234 + (j - 90) * 204, 643, 198, 54]
                    };
                    let can = *phase == 2 && !label.is_empty();
                    self.row(
                        b,
                        label,
                        *row == i && can,
                        32.,
                        can.then_some(Intent::Name(i)),
                    );
                }
                if *phase == 2 {
                    self.actions(&[Action(Pad::B, "Delete"), Action(Pad::Y, "End")])
                } else {
                    self.actions(&[Action(Pad::B, "Cancel"), Action(Pad::A, "OK")])
                }
            }
        }
    }
    pub fn capture(&self, (pixels, w, h): &zakuro_core::Screen, aspect: f32) -> Pixmap {
        let width = if aspect > 1.8 {
            (720. * aspect).round() as u32
        } else {
            1280
        };
        let height = (width as f32 / aspect).round() as u32;
        let mut out = Pixmap::new(width, height).unwrap();
        let src = PixmapRef::from_bytes(pixels, *w, *h).unwrap();
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };
        out.draw_pixmap(
            0,
            0,
            src,
            &paint,
            Transform::from_scale(width as f32 / *w as f32, height as f32 / *h as f32),
            None,
        );
        if self.previous != View::Hidden {
            let (x, y) = ((width as i32 - 1280) / 2, (height as i32 - 720) / 2);
            out.draw_pixmap(
                x,
                y,
                self.canvas.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        out
    }
}
