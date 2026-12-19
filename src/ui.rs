mod book;
mod camp;
mod destinations;
mod fill;
mod mido;
mod shop;
mod status;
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
    canvas: Pixmap,
    panel: camp::Panel,
    previews: std::collections::HashMap<u16, Option<Pixmap>>,
    font: FontArc,
    art: crate::iv_art::Atlas,
    motion: crate::motion::Motion,
    list_motion: crate::motion::Motion,
    target_since: Option<u64>,
    glow: [u8; 3],
    feedback: crate::battle::FeedbackQueue,
    number: Pixmap,
    animation: [bool; 2],
    eye: Pixmap,
    terrain: crate::chart::Terrain,
    hits: Vec<(Box2, Intent)>,
    previous: View,
    pub revision: u64,
    pub damage: Option<[[u32; 4]; 1]>,
    gamepad: Option<crate::desktop::Legends>,
}
impl Ui {
    pub fn new(title: Option<&zakuro_fs::Title>, aspect: f32) -> Result<Self> {
        let art = title.map(crate::iv_art::Atlas::load).unwrap_or_default();
        Ok(Self {
            previews: Default::default(),
            motion: Default::default(),
            list_motion: Default::default(),
            target_since: None,
            glow: [0; 3],
            feedback: Default::default(),
            number: Pixmap::new(96, 44).unwrap(),
            animation: [false; 2],
            eye: Pixmap::new(32, 16).unwrap(),
            terrain: Default::default(),
            panel: camp::Panel::new(&art, aspect),
            art,
            canvas: Pixmap::new(1280, 720).unwrap(),
            font: FontArc::try_from_slice(include_bytes!("../assets/NotoSans-SemiBold.ttf"))?,
            hits: Vec::new(),
            previous: View::Hidden,
            revision: 1,
            damage: None,
            gamepad: None,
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
    fn rect(&mut self, bounds: Box2, c: u32, a: u8) {
        fill::fill(&mut self.canvas, bounds, c, a);
    }
    fn text(&mut self, b: Box2, c: u32, px: f32, s: &str) {
        self.align(b, c, px, s, 0.5)
    }
    fn align(&mut self, [x, y, w, h]: Box2, c: u32, px: f32, s: &str, align: f32) {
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
        let mut cursor = (x as f32 + 6. + ((w - 12) as f32 - width * ratio) * align).round();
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
        crate::desktop::legend(p, self.gamepad)
    }
    pub fn prepare(
        &mut self,
        title: &zakuro_fs::Title,
        view: &View,
        m: &zakuro_core::memory::Memory,
        frame: u64,
    ) {
        if matches!(view,View::Battle(b) if b.enemies.is_some()) {
            self.target_since.get_or_insert(frame);
        } else {
            self.target_since = None;
        }
        let (context, row) = match view {
            View::Title {
                row, audio: false, ..
            } => (600, *row),
            View::Book(v) => {
                for entry in &v.rows {
                    self.art.prepare(title, entry.demon.id);
                }
                (800 + v.menu.len() as u64, v.focus)
            }
            View::Mido(v) => {
                for &id in &v.species {
                    self.art.prepare(title, id);
                }
                (700 + v.phase as u64, v.row)
            }
            View::Town(t) => {
                if let Some(id) = t.image {
                    self.previews
                        .entry(id)
                        .or_insert_with(|| crate::town::preview(title, id));
                }
                (0x100000000 + u64::from(t.area), t.row)
            }
            View::Challenges(q) => (500 + u64::from(q.sort.is_some()), q.sort.unwrap_or(q.row)),
            View::Camp(c) => (1 + c.labels.len() as u64, c.row),
            View::Choice { rows, row, .. } => (200 + rows.len() as u64, *row),
            View::Battle(b) if !b.commands.is_empty() => (100 + b.actor as u64, b.row),
            _ => (0, 0),
        };
        let (list, entry) = match view {
            View::Battle(b) if !b.commands.is_empty() && !b.list.is_empty() => {
                (1000 + b.mode as u64 * 4 + b.actor as u64, b.selected)
            }
            _ => (0, 0),
        };
        // Sample motion on every tick, including sparse screenshot runs
        // and dropped presentations. Latch the last unsent change.
        self.animation[0] |= self.motion.advance(context, row, frame);
        self.animation[1] |= self.list_motion.advance(list, entry, frame);
        self.feedback.sample(view, m, frame);
        self.terrain.prepare(title, m);
        let members = match view {
            View::Status(v) => {
                if let crate::status::Content::History {
                    entries, selected, ..
                } = &v.content
                {
                    for &(id, _) in entries.iter().skip(selected / 36 * 36).take(36) {
                        self.art.prepare(title, id);
                    }
                }
                if let crate::status::Content::Roster { slots, .. } = &v.content {
                    for h in slots.iter().flatten() {
                        self.art.prepare(title, h.species);
                    }
                }
                return;
            }
            View::Skills(v) => {
                for (h, _) in &v.list {
                    self.art.prepare(title, h.species);
                }
                return;
            }
            View::Battle(b) => &b.members,
            View::Camp(c) => {
                for h in c.reserves.iter().flatten() {
                    self.art.prepare(title, h.species)
                }
                &c.members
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
    fn card(&mut self, x: i32, y: i32, h: &crate::pages::Hero, active: bool) {
        self.plate([x, y, 276, 98], active);
        self.art.portrait(
            &mut self.canvas,
            h.species,
            [x + 5, y + 2, 59, 94],
            if h.hp > 0 { 1. } else { 0.42 },
        );
        self.rect([x + 65, y + 4, 1, 90], 0x80878b, 160);
        self.align(
            [x + 67, y + 1, 144, 34],
            if active { LIME } else { PAPER },
            30.,
            &h.name,
            0.,
        );
        self.text(
            [x + 209, y + 1, 66, 34],
            GOLD,
            23.,
            &format!("Lv.{}", h.level),
        );
        for (i, (label, value, max, color)) in [
            ("HP", h.hp, h.max_hp, 0xffc147),
            ("MP", h.mp, h.max_mp, 0x74dfff),
        ]
        .into_iter()
        .enumerate()
        {
            let top = y + 34 + i as i32 * 30;
            self.text([x + 66, top, 42, 29], color, 22., label);
            self.rect([x + 108, top + 9, 76, 11], 0x353b43, 255);
            let width = 76 * value as i32 / max.max(1) as i32;
            if width > 0 {
                self.rect([x + 108, top + 9, width, 11], color, 255);
                self.rect([x + 108, top + 9, width, 3], PAPER, 121);
            }
            self.text(
                [x + 184, top, 90, 29],
                if value == 0 { 0xff735c } else { PAPER },
                25.,
                &format!("{value}/{max}"),
            );
        }
    }
    fn commands(&mut self, labels: &[String], selected: usize, battle: bool, enabled: bool) {
        let step = if battle {
            103
        } else {
            161.min(1196 / labels.len().max(1) as i32)
        };
        let left = if battle {
            1260 - step * labels.len() as i32
        } else {
            640 - step * labels.len() as i32 / 2
        };
        let y = if battle { 536 } else { 470 };
        for (i, label) in labels.iter().enumerate() {
            let active = i == selected;
            let x = left + step * i as i32;
            let side = 66 + (16. * self.motion.lift(i)).round() as i32;
            let top = y + 82 - side;
            let box2 = [x + (step - side) / 2, top, side, side];
            let (bank, n) = if battle {
                ("battlelow", 221)
            } else {
                ("commandmenu", 34)
            };
            self.plate(box2, active);
            self.art.sprite(
                &mut self.canvas,
                bank,
                0,
                n + active as u16,
                box2,
                if active { 0.64 } else { 0.24 },
            );
            if active {
                self.rect([box2[0] + 4, top + 4, side - 8, side - 8], 0x99ef29, 255);
                self.art.sprite(
                    &mut self.canvas,
                    "partypanel",
                    0,
                    16,
                    [box2[0] - 5, top - 4, side + 10, side + 9],
                    0.96,
                );
            }
            self.art.command(
                &mut self.canvas,
                label,
                battle,
                [box2[0] + 10, top + 10, side - 20, side - 20],
                active,
            );
            self.rect([x + 1, y + 80, step - 2, 32], INK, 218);
            self.text(
                [x + 1, y + 80, step - 2, 32],
                if active { LIME } else { PAPER },
                27.,
                label,
            );
            if enabled {
                self.hits.push((
                    [x, y - 4, step, 116],
                    if battle {
                        Intent::Battle(i)
                    } else {
                        Intent::Camp(i)
                    },
                ))
            }
        }
    }
    fn badges(&mut self, x: i32, y: i32, h: &crate::pages::Hero, rank: Option<u16>) {
        if h.hp > 0 {
            if let Some(n) = rank {
                self.art
                    .sprite(&mut self.canvas, "battlelow", 0, 17, [x, y, 40, 22], 1.);
                self.art.sprite(
                    &mut self.canvas,
                    "battlelow",
                    0,
                    19 + n,
                    [x + 11, y + 2, 18, 18],
                    1.,
                );
            }
        }
        if h.hp == 0 || h.smirk {
            self.art.sprite(
                &mut self.canvas,
                "icon",
                0,
                if h.hp == 0 { 5 } else { 8 },
                [x + 18, y - 24, 26, 26],
                1.,
            );
        }
    }
    fn target_strip(&mut self, targets: &crate::targets::Targets) {
        let step = (648 / targets.cells() as i32).min(96);
        let w = step - 12;
        for cell in 0..targets.cells() {
            let Some(slot) = targets.draw(&self.art, &mut self.eye, cell, self.glow) else {
                continue;
            };
            let x = 318 + step * cell as i32;
            let area = [x, 78, step - 4, w / 2 + 8];
            let marked = targets.marks & (1 << slot) != 0;
            self.rect(area, if marked { LIME } else { 0x596673 }, 255);
            self.rect([x + 2, 80, w + 4, w / 2 + 4], INK, 255);
            crate::iv_art::blit(&mut self.canvas, &self.eye, [x + 4, 82, w, w / 2], 1.);
            if targets.single().is_some() {
                self.hits.push((area, Intent::Enemy(slot)));
            }
        }
    }
    fn battle(&mut self, b: &crate::battle::Battle) {
        let selecting = !b.commands.is_empty() || matches!(b.mode, 19 | 34);
        for (i, h) in &b.members {
            if selecting {
                let y = 13 + *i as i32 * 104;
                let chosen = b.target.unwrap_or(b.actor) == *i;
                let x = if chosen { 25 } else { 13 };
                self.card(x, y, h, chosen);
                self.badges(
                    x + 4,
                    y + 75,
                    h,
                    if b.actor == *i { b.order[*i] } else { None },
                );
                if b.target.is_some() {
                    self.hits.push(([x, y, 276, 98], Intent::Ally(*i)));
                    if chosen {
                        self.row([x + 279, y + 30, 100, 38], "Target", true, 28., None);
                    }
                }
            } else {
                let x = 14 + *i as i32 * 130;
                self.plate([x, 12, 127, 68], false);
                self.art
                    .portrait(&mut self.canvas, h.species, [x + 2, 14, 41, 64], 1.);
                self.text([x + 43, 13, 82, 33], GOLD, 30., &h.hp.to_string());
                self.text([x + 43, 45, 82, 33], 0x7edbff, 30., &h.mp.to_string());
                self.badges(x + 1, 57, h, b.order[*i]);
                if let Some(pose) = self.feedback.visible.smirks[*i] {
                    self.art.sprite(
                        &mut self.canvas,
                        "battlelow",
                        3,
                        2,
                        pose.bounds(x),
                        pose.alpha,
                    );
                }
                let damage = self.feedback.visible.damage[*i];
                if damage.amount != 0
                    && !damage.draw(&self.art, &mut self.canvas, &mut self.number, x, 82)
                {
                    self.plate([x, 82, 127, 46], false);
                    self.text(
                        [x, 82, 127, 46],
                        if damage.amount < 0 { 0xff8866 } else { LIME },
                        41.,
                        &format!("{:+}", damage.amount),
                    );
                }
            }
        }
        if !b.commands.is_empty() {
            self.commands(&b.commands, b.row, true, b.mode == 1);
            self.battle_grid(b);
            let n = b
                .keys
                .iter()
                .take_while(|v| !matches!(v.0, Pad::A | Pad::B))
                .count();
            self.actions_at(&b.keys[..n], 16 + n as i32 * 186, 547);
            self.actions_at(&b.keys[n..], 1260, 660);
            if !b.help.trim().is_empty() {
                self.plate([16, 604, 610, 97], false);
                for (i, line) in b.help.lines().take(2).enumerate() {
                    self.align(
                        [26, 611 + i as i32 * 40, 590, 40],
                        if i == 0 { PAPER } else { 0xcfded8 },
                        30.,
                        line,
                        0.,
                    );
                }
            }
        } else if matches!(b.mode, 19 | 34) {
            if let Some(targets) = &b.enemies {
                self.target_strip(targets);
            }
            if let Some(entry) = b.list.get(b.selected) {
                self.move_row(entry, [318, 13, 402, 54], true)
            }
            self.actions_at(&b.keys, 1260, 660);
        }
    }
    fn battle_grid(&mut self, b: &crate::battle::Battle) {
        let start = b.selected / 6 * 6;
        let rows = b.list.iter().enumerate().skip(start).take(6);
        let top = (421 - rows.len() as i32 * 48).max(165);
        // Raise the chosen skill last so its full footprint wins both
        // blending and pointer testing against adjacent rows.
        for active in [false, true] {
            for (i, entry) in rows.clone().filter(|(i, _)| (*i == b.selected) == active) {
                let lift = self.list_motion.lift(i);
                let grow = (25. * lift).round() as i32;
                let dy = (4. * lift).round() as i32;
                let y = top + 48 * (i - start) as i32;
                let area = [875 - grow, y - dy, 383 + grow, 45 + 2 * dy];
                self.move_row(entry, area, active);
                self.hits.push((area, Intent::Move(i)));
            }
        }
    }
    fn move_row(&mut self, entry: &crate::battle::Entry, area: Box2, on: bool) {
        let [x, y, w, h] = area;
        self.plate(area, on);
        let mid = y + h / 2;
        if let Some(icon) = entry.icon {
            self.art.sprite(
                &mut self.canvas,
                "icon",
                1,
                icon,
                [x + 10, mid - 16, 32, 32],
                1.,
            );
        }
        let fg = if on { LIME } else { PAPER };
        self.align(
            [x + 46, y, w - 157, h],
            fg,
            if on { 34. } else { 30. },
            &entry.name,
            0.,
        );
        if !entry.detail.is_empty() {
            self.rect([x + w - 104, mid - 16, 95, 32], 0x010408, 238);
            if let Some(cost) = entry.detail.strip_suffix(" MP") {
                self.align([x + w - 104, mid - 17, 54, 34], PAPER, 29., cost, 1.);
                self.text([x + w - 52, mid - 16, 44, 32], LIME, 23., "MP");
            } else {
                self.align(
                    [x + w - 104, mid - 17, 93, 34],
                    PAPER,
                    28.,
                    &entry.detail,
                    1.,
                )
            }
        }
    }
    fn chart(&mut self, c: &crate::chart::Chart, a: &[Action]) {
        if !self.terrain.ready(c) {
            return self.actions(a);
        }
        const CX: i32 = 1104;
        const CY: i32 = 211;
        self.plate([CX - 150, CY - 147, 300, 253], false);
        self.text([CX - 148, CY - 146, 296, 42], PAPER, 26., &c.title);
        self.rect([CX - 148, CY - 102, 296, 204], 0x08111a, 251);
        for x in (CX - 148..CX + 148).step_by(24) {
            self.rect([x, CY - 102, 1, 204], 0x245267, 120)
        }
        for y in (CY - 102..CY + 102).step_by(24) {
            self.rect([CX - 148, y, 296, 1], 0x245267, 120)
        }
        self.terrain.draw(c, &mut self.canvas, [CX, CY]);
        for &(id, x, y) in &c.markers {
            let (x, y) = (CX + 2 * (x - c.x), CY + 2 * (y - c.y));
            if (x - CX).abs() <= 135 && (y - CY).abs() <= 89 {
                if id / 1000 == 7 {
                    self.art.sprite(
                        &mut self.canvas,
                        "icon",
                        7,
                        id % 1000,
                        [x - 13, y - 13, 26, 26],
                        1.,
                    );
                }
            }
        }
        let angle = (c.heading as f32).to_radians();
        let (dx, dy) = angle.sin_cos();
        for (size, color) in [(16., INK), (12., 0x22efff)] {
            let mut path = tiny_skia::PathBuilder::new();
            for (i, (x, y)) in [(0., 1.25), (-0.76, -0.8), (0., -0.47), (0.76, -0.8)]
                .into_iter()
                .enumerate()
            {
                let px = CX as f32 + size * (dy * x + dx * y);
                let py = CY as f32 + size * (-dx * x + dy * y);
                if i == 0 {
                    path.move_to(px, py)
                } else {
                    path.line_to(px, py)
                }
            }
            path.close();
            let mut paint = Paint::default();
            paint.set_color_rgba8((color >> 16) as u8, (color >> 8) as u8, color as u8, 255);
            self.canvas.fill_path(
                &path.finish().unwrap(),
                &paint,
                tiny_skia::FillRule::Winding,
                Transform::identity(),
                None,
            )
        }
        for (i, chunk) in a.chunks(2).enumerate() {
            self.actions_at(chunk, CX + 150, CY + 111 + 50 * i as i32)
        }
    }
    fn choice(&mut self, rows: &[String], row: usize, held: Option<&(String, u32)>) {
        // The guest story caption starts at the bottom quarter. Keep short
        // prompts at the upper edge, clear of the speaker and name banner.
        let step = (410 / rows.len() as i32).min(56);
        let font = self.font.as_scaled(34.);
        let width = rows
            .iter()
            .map(|s| {
                s.chars()
                    .map(|c| font.h_advance(font.glyph_id(c)))
                    .sum::<f32>()
                    .ceil() as i32
            })
            .max()
            .unwrap_or(0);
        let w = (width + 92).clamp(270, 880);
        let h = step * rows.len() as i32;
        let x = 1258 - w;
        let y = if let Some((name, count)) = held {
            self.plate([819, 79, 439, 48], false);
            self.align([829, 79, 322, 48], PAPER, 31., name, 0.);
            self.align([1150, 79, 98, 48], GOLD, 31., &format!("× {count}"), 1.);
            139
        } else {
            81
        };
        self.rect([x - 4, y - 6, w + 8, h + 12], 0x050607, 249);
        self.rect([x, y, w, h], 0xf6f5f7, 248);
        self.art
            .sprite(&mut self.canvas, "partypanel", 2, 0, [x, y, w, h], 0.20);
        for yy in (y..y + h).step_by(4) {
            self.rect([x, yy, w, 1], 0x60626b, 20);
        }
        for (i, label) in rows.iter().enumerate() {
            let top = y + step * i as i32;
            let selected = i == row;
            let extra = (16. * self.motion.lift(i)).round() as i32;
            let bounds = [x - extra, top, w + extra, step];
            if selected {
                self.rect(bounds, 0x030406, 255);
                self.rect([x - extra, top, 3, step], LIME, 255);
                let mid = top + step / 2;
                for k in 0..12 {
                    self.rect([x + 18 - extra + k, mid - 12 + k, 1, 25 - 2 * k], LIME, 255);
                }
            }
            self.align(
                [x + 36, top, w - 42, step],
                if selected { 0xbaff28 } else { 0x101014 },
                34.,
                label,
                0.,
            );
            self.hits.push((bounds, Intent::Choice(i)));
        }
    }
    fn actions(&mut self, a: &[Action]) {
        if a.is_empty() {
            return;
        }
        if a.iter()
            .any(|Action(_, s)| matches!(*s, "Camera" | "Attack" | "Menu"))
        {
            self.actions_at(a, 1252, 72);
            return;
        }
        // Keep the middle of the picture clear for the speaker. The lower
        // edge is reserved for dialogue, even between consecutive lines.
        if a.len() >= 3 && a.iter().any(|a| a.1 == "Fast-forward") {
            for (i, row) in a.chunks(2).enumerate() {
                self.keycaps(row, 14 + 54 * i as i32);
            }
        } else {
            self.keycaps(a, 14);
        }
    }
    fn keycaps(&mut self, a: &[Action], y: i32) {
        // Width follows the live binding, including Enter and shoulder keys.
        let mut right = 1260;
        for Action(k, label) in a.iter().rev() {
            let legend = self.key(*k);
            let cap = match legend.len() {
                0..=1 => 34,
                2 => 42,
                3 => 50,
                _ => 66,
            };
            let label = if *label == "Fast-forward" {
                "FFWD"
            } else {
                *label
            };
            let w = cap
                + match label {
                    "Hide text" => 119,
                    "FFWD" => 91,
                    "Cancel" => 100,
                    "OK" => 62,
                    _ => 84,
                };
            let x = right - w;
            let bounds = [x, y, w, 46];
            self.rect([x - 3, y - 3, w + 6, 52], 0x566167, 230);
            self.rect(bounds, 0x030509, 240);
            self.art.sprite(
                &mut self.canvas,
                "buttonhelp",
                0,
                2,
                [x + 6, y + 7, cap, 32],
                1.,
            );
            self.text([x + 6, y + 7, cap, 32], INK, 24., legend);
            self.text([x + cap + 6, y, w - cap - 8, 46], PAPER, 26., label);
            self.hits.push((bounds, Intent::Key(*k)));
            right = x - 3;
        }
    }
    fn actions_at(&mut self, a: &[Action], mut right: i32, y: i32) {
        for Action(key, label) in a.iter().rev() {
            let w = if label.len() > 9 { 221 } else { 181 };
            let x = right - w;
            self.rect([x, y, w, 46], INK, 225);
            self.art.sprite(
                &mut self.canvas,
                "buttonhelp",
                0,
                3,
                [x + 5, y + 5, 56, 36],
                1.,
            );
            self.text([x + 5, y + 5, 56, 36], PAPER, 28., self.key(*key));
            self.text([x + 61, y, w - 61, 46], PAPER, 26., label);
            self.hits.push(([x, y, w, 46], Intent::Key(*key)));
            right = x - 5;
        }
    }
    fn clear_patch(&mut self, bounds: [u32; 4]) {
        self.damage = Some([bounds]);
        let [l, t, r, b] = bounds.map(|v| v as usize);
        for row in self
            .canvas
            .data_mut()
            .chunks_exact_mut(1280 * 4)
            .take(b)
            .skip(t)
        {
            row[l * 4..r * 4].fill(0);
        }
        self.revision += 1;
    }
    fn paint(&mut self, view: &View, frame: u64, pad: Option<crate::desktop::Legends>) {
        let [buttons, grid] = std::mem::take(&mut self.animation);
        let moving = buttons || grid;
        let old_glow = self.glow;
        self.glow = self.target_since.map_or([0; 3], |t| {
            crate::targets::Targets::glow(frame.saturating_sub(t))
        });
        let pop_changed = self.feedback.latch();
        if !pop_changed && moving && self.previous == *view && self.gamepad == pad {
            match view {
                View::Battle(b)
                    if grid && !buttons && !b.list.is_empty() && !b.commands.is_empty() =>
                {
                    self.clear_patch([845, 156, 1262, 460]);
                    self.hits.retain(|(_, h)| !matches!(h, Intent::Move(_)));
                    self.battle_grid(b);
                    return;
                }
                View::Camp(c) if buttons && !c.labels.is_empty() && c.stock.sort.is_none() => {
                    self.damage = Some([[0, 461, 1280, 588]]);
                    self.revision += 1;
                    let range = 461 * 1280 * 4..588 * 1280 * 4;
                    self.canvas.data_mut()[range.clone()]
                        .copy_from_slice(&self.panel.backdrop.data()[range]);
                    self.hits.retain(|(_, h)| !matches!(h, Intent::Camp(_)));
                    self.commands(&c.labels, c.row, false, true);
                    return;
                }
                View::Battle(b) if buttons && !grid && !b.commands.is_empty() => {
                    self.clear_patch([635, 530, 1270, 650]);
                    self.hits.retain(|(_, h)| !matches!(h, Intent::Battle(_)));
                    self.commands(&b.commands, b.row, true, b.mode == 1);
                    return;
                }
                _ => (),
            }
        }
        if !moving && !pop_changed && self.previous == *view && self.gamepad == pad {
            if old_glow != self.glow {
                if let View::Battle(b) = view {
                    if let Some(t) = &b.enemies {
                        self.clear_patch([316, 76, 968, 130]);
                        self.hits.retain(|(_, h)| !matches!(h, Intent::Enemy(_)));
                        self.target_strip(t);
                    }
                }
            }
            return;
        }
        // The map alone can move every tick. Keep stationary controls
        // and their hit regions, and upload only the map's changed bounds.
        if let (View::Field(before, old), View::Field(now, new)) = (&self.previous, view) {
            if before.atlas == now.atlas
                && self.terrain.ready(now)
                && old == new
                && self.gamepad == pad
            {
                self.clear_patch([950, 60, 1259, 321]);
                self.chart(now, &[]);
                self.previous = view.clone();
                return;
            }
        }
        self.damage = None;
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
            View::Town(v) => self.town(v),
            View::Challenges(v) => self.challenges(v),
            View::Camp(c) => self.camp(c),
            View::Inventory(v) => self.inventory(v),
            View::Status(v) => self.status(v),
            View::Shop(v) => self.shop(v),
            View::Book(v) => self.book(v),
            View::Mido(v) => self.mido(v),
            View::Skills(v) => self.skills(v),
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
            View::Battle(b) => self.battle(b),
            View::ResultNext => self.actions_at(&[Action(Pad::A, "Next")], 795, 14),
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
            View::Field(c, a) => self.chart(c, a),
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
            View::Choice {
                held,
                rows,
                row,
                keys,
                help,
            } => {
                if help.iter().any(|s| !s.is_empty()) {
                    self.travel_help([44, 338, 560, 90], help);
                }
                self.actions(keys);
                self.choice(rows, *row, held.as_ref());
            }
            View::Title {
                row,
                rows,
                help,
                audio,
            } => {
                if !*audio {
                    self.rect([0, 566, 1280, 154], INK, 255);
                    self.rect([0, 566, 1280, 2], GOLD, 255);
                    for (i, label) in rows.iter().enumerate() {
                        let lift = (10. * self.motion.lift(i)).round() as i32;
                        let bounds = [42 + i as i32 * 301, 590 - lift, 293, 62 + lift];
                        let active = *row == i;
                        self.plate(bounds, active);
                        self.text(bounds, if active { LIME } else { PAPER }, 34., label);
                        self.hits.push((bounds, Intent::Title(i)));
                    }
                    self.align([44, 661, 978, 50], PAPER, 29., help, 0.);
                    self.actions_at(&[Action(Pad::A, "OK")], 1238, 664);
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
                self.rect([0, 346, 1280, 2], GOLD, 255);
                self.align([119, 352, 350, 48], GOLD, 32., "Enter a name.", 0.);
                if *phase == 2 {
                    self.actions_at(
                        &[
                            Action(Pad::R, "Hide text"),
                            Action(Pad::B, "Delete"),
                            Action(Pad::Y, "End"),
                            Action(Pad::A, "OK"),
                        ],
                        1162,
                        352,
                    );
                }
                for (i, label) in keys.iter().enumerate() {
                    let j = i as i32;
                    let b = if i < 90 {
                        [
                            119 + j % 15 * 68 + (j % 15) / 5 * 13,
                            403 + j / 15 * 41,
                            65,
                            38,
                        ]
                    } else {
                        [234 + (j - 90) * 204, 657, 198, 51]
                    };
                    let can = *phase == 2 && !label.is_empty();
                    let active = *row == i && can;
                    if i >= 90 {
                        self.plate(b, active);
                        self.text(b, if active { LIME } else { PAPER }, 31., label);
                    } else {
                        self.rect(
                            b,
                            if active {
                                LIME
                            } else if can {
                                0xe2e6df
                            } else {
                                0x344148
                            },
                            255,
                        );
                        if active {
                            self.rect([b[0] + 2, b[1] + 2, b[2] - 4, b[3] - 4], INK, 255);
                        }
                        self.text(b, if active { LIME } else { INK }, 31., label);
                    }
                    if can {
                        self.hits.push((b, Intent::Name(i)));
                    }
                }
            }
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
        let transform = if let Some([x, y, rw, rh]) = self.detail_rect() {
            out.fill(tiny_skia::Color::from_rgba8(9, 13, 15, 255));
            Transform::from_scale(rw / *w as f32, rh / *h as f32).post_translate(
                x + (width - 1280) as f32 * 0.5,
                y + (height - 720) as f32 * 0.5,
            )
        } else {
            Transform::from_scale(width as f32 / *w as f32, height as f32 / *h as f32)
        };
        out.draw_pixmap(0, 0, src, &paint, transform, None);
        if self.previous != View::Hidden {
            let layer = self.layer();
            let (x, y) = (
                ((width - layer.width()) / 2) as i32,
                ((height - layer.height()) / 2) as i32,
            );
            out.draw_pixmap(
                x,
                y,
                layer.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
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
