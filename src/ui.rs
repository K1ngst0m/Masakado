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
    fn actions(&mut self, a: &[Action]) {
        let mut right = 1252;
        for Action(key, label) in a.iter().rev() {
            let w = if label.len() > 9 { 221 } else { 181 };
            let x = right - w;
            self.rect([x, 20, w, 46], INK, 225);
            self.rect([x + 5, 25, 56, 36], 0x384344, 255);
            self.text([x + 5, 25, 56, 36], LIME, 23., self.key(*key));
            self.text([x + 61, 20, w - 61, 46], PAPER, 26., label);
            self.hits.push(([x, 20, w, 46], Intent::Key(*key)));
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
