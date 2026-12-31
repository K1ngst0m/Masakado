//! Decode the USA title's Rodin A8 pages and battle number tiles once.
//! The sheet and metrics come from the mounted game, including replacements.
use super::surface::Surface;
use super::{Box2, Ui};
use crate::iv_art::{cached_sheet, read, replacement};
use ab_glyph::{Font, FontRef};
use std::collections::HashMap;
use tiny_skia::Pixmap;
use zakuro_core::memory::TextCodec;
use zakuro_fs::Title;
use zakuro_gpu::pack::Pack;
use zakuro_gpu::texture::{sample_texel, TextureFormat};

fn half(b: &[u8], pos: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        b.get(pos..)?.first_chunk::<2>().copied()?,
    ))
}
fn word(b: &[u8], pos: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(pos..)?.first_chunk::<4>().copied()?) as usize)
}

/// The guest's faces for names in a list, for raised rows and help, and
/// for figures.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Strike {
    Small,
    Text,
    Figures,
}

impl Strike {
    /// Rows of the guest's screen in one cell.
    pub(super) fn height(self) -> f32 {
        match self {
            Self::Small => 11.,
            Self::Text => 15.,
            Self::Figures => 12.,
        }
    }
}

#[derive(Default)]
pub(super) struct Fonts {
    ready: bool,
    pub(super) smooth: bool,
    small: Face,
    text: Face,
    figures: Face,
}
impl Fonts {
    // Keep the existing align() layout boxes, including their inset, but
    // choose IV's UI strikes before falling back for unsupported characters.
    fn face(&self, px: f32) -> (&Face, i32) {
        let height = match px as i32 {
            0..=24 => (px * 0.86).round() as i32,
            25..=29 => 22,
            30..=37 => 30,
            _ => (px * 0.86).round() as i32,
        };
        let small = height <= 22;
        (if small { &self.small } else { &self.text }, height)
    }

    pub(super) fn label(
        &self,
        dst: &mut impl Surface,
        [x, y, w, h]: Box2,
        c: u32,
        px: f32,
        text: &str,
        align: f32,
    ) -> bool {
        let height = self.face(px).1.min(h);
        let face = if height <= 22 {
            &self.small
        } else {
            &self.text
        };
        let pad = 6.min(w / 6);
        face.paint(
            dst,
            [x + pad, y + (h - height) / 2, w - 2 * pad, height],
            c,
            text,
            align,
            self.smooth,
        )
    }
    /// How wide `label` sets a text, without its margins.
    pub(super) fn label_width(&self, text: &str, px: f32) -> Option<f32> {
        let (face, height) = self.face(px);
        let width = face.span(text, self.smooth)?;
        (face.h > 0).then(|| width * height as f32 / face.h as f32)
    }
    /// How far down a name this tall goes for its letters to be in the middle
    /// of its line. The cells of the font keep room below for the tail of a
    /// "p", so its capitals sit high. Those of one row all go the same way.
    pub(super) fn lowered(&self, s: &str, height: i32) -> i32 {
        let latin = s.is_ascii().then_some("H");
        let ink = self.text.ink(latin.unwrap_or(s));
        let down = ink.map_or(0., |[top, bottom]| 0.5 - (top + bottom) / 2.);
        (down * height as f32).round() as i32
    }
    /// How far right a key's own letters go for the same reason. An "E" has
    /// more room behind it than before it.
    pub(super) fn evened(&self, s: &str, height: i32) -> i32 {
        let face = &self.small;
        let edge = |c: Option<char>| face.glyphs.get(&c?)?.edges;
        let (first, last) = (edge(s.chars().next()), edge(s.chars().next_back()));
        let Some(([left, _], [_, right])) = first.zip(last) else {
            return 0;
        };
        ((right - left) / 2. * height as f32 / face.h.max(1) as f32).round() as i32
    }
    /// How wide `label` sets a key's text when it has all the room it wants.
    pub(super) fn key_label(&self, text: &str) -> Option<i32> {
        let face = &self.small;
        let width = face.span(text, self.smooth)?;
        (face.h > 0).then(|| (width * 22. / face.h as f32).ceil() as i32)
    }
    pub(super) fn prepare(&mut self, t: &Title, pack: Option<&Pack>, codec: Option<&TextCodec>) {
        if self.ready {
            return;
        }
        self.ready = true;
        for (face, path) in [
            (&mut self.small, "font/rodin_12_12.bcfnt"),
            (&mut self.text, "font/rodin_14_14.bcfnt"),
        ] {
            *face = read(t, path)
                .and_then(|b| {
                    let mut face = Face::rodin(&b, pack, codec, 2)?;
                    if pack.is_some() {
                        face.fine = Face::rodin(&b, pack, codec, 4).map(Box::new);
                    }
                    Some(face)
                })
                .unwrap_or_default();
        }
        self.figures = Face::digits(t, pack, 2).unwrap_or_default();
        if pack.is_some() {
            self.figures.fine = Face::digits(t, pack, 4).map(Box::new);
        }
    }
}
#[derive(Default)]
struct Face {
    h: i32,
    glyphs: HashMap<char, Glyph>,
    // Battle digits rarely land on whole pixels, so average them.
    antialias: bool,
    // From sharper pictures, for lettering larger than two pixels a texel.
    fine: Option<Box<Face>>,
}
struct Glyph {
    left: i32,
    advance: i32,
    width: i32,
    mask: Vec<u8>,
    scale: i32,
    edges: Option<[f32; 2]>,
}
// Measure both side bearings on the active sheet. Count partial edge
// coverage instead of rounding every glyph to a whole source pixel.
fn bearings(mask: &[u8], stride: i32, scale: i32, left: i8, advance: u8) -> [f32; 2] {
    let cols = stride as usize;
    let inset = |reverse: bool| {
        let mut edge = 0.;
        for i in 0..cols {
            let x = if reverse { cols - 1 - i } else { i };
            let opacity = *mask[x..].iter().step_by(cols).max().unwrap_or(&0);
            edge += 1. - opacity as f32 / 255.;
            if opacity >= 128 {
                break;
            }
        }
        edge / scale as f32
    };
    [
        left as f32 + inset(false),
        advance as f32 - left as f32 - (stride / scale) as f32 + inset(true),
    ]
}

// Gaps are fractions of the Rodin cell height. Diagonals and punctuation
// leave more apparent whitespace than parallel upright stems.
fn tracking(a: char, b: char, height: f32, gap: f32, space: Option<f32>) -> f32 {
    if let Some(width) = space {
        return (0.32 * height - gap - width).clamp(-1.6, 0.52);
    }
    if a.is_ascii_digit() || b.is_ascii_digit() {
        return 0.;
    }
    let fraction = match (a, b) {
        (_, ',' | '.' | ';' | ':') => 0.064,
        ('W' | 'V' | 'T' | 'Y', 'a' | 'o' | 'e' | 'u') => 0.052,
        ('a' | 'o' | 'e', 'v' | 'w' | 'y')
        | ('v' | 'w' | 'y' | 'r' | 't' | 'f', 'a' | 'c' | 'o' | 'e') => 0.071,
        ('m' | 'n' | 'l' | 'i' | 'h' | 'u', 'i' | 'l' | 'm' | 'n' | 'h' | 'u') => 0.103,
        // Two stems side by side look closer than they are, and letters
        // that leave room on their right look further apart.
        ('H' | 'I' | 'J' | 'M' | 'N' | 'U', b) if "BDEFHIKLMNPRU".contains(b) => 0.15,
        ('A' | 'E' | 'F' | 'K' | 'L' | 'R' | 'T' | 'V'..='Z', 'A'..='Z') => 0.075,
        ('A'..='Z', 'A'..='Z') => 0.115,
        _ => 0.088,
    };
    // A pack's K can be much narrower than its slot.
    let capitals = a.is_ascii_uppercase() && b.is_ascii_uppercase();
    let least = if capitals { -1.6 } else { -0.85 };
    (fraction * height - gap).clamp(least, 0.52)
}

impl Glyph {
    // Sample alpha with a transparent border. Restore stroke contrast after
    // filtering the low-resolution mask, more gently for replacement art.
    fn coverage(&self, pitch: i32, u: f32, v: f32) -> u16 {
        let x = u.floor() as i32;
        let y = v.floor() as i32;
        let ax = u - x as f32;
        let ay = v - y as f32;
        let tap = |x: i32, y: i32| {
            if (0..pitch).contains(&x) {
                self.mask
                    .get((y * pitch + x) as usize)
                    .copied()
                    .unwrap_or(0) as f32
            } else {
                0.
            }
        };
        let mix = |y| tap(x, y) * (1. - ax) + tap(x + 1, y) * ax;
        let a = mix(y) * (1. - ay) + mix(y + 1) * ay;
        let contrast = if self.scale == 1 { 1.65 } else { 1.16 };
        ((a - 126.) * contrast + 126.5).clamp(0., 255.) as u16
    }
}

fn alpha(img: &Pixmap, x: usize, y: usize, w: usize, h: usize, s: usize) -> Vec<u8> {
    let mut mask = Vec::with_capacity(w * h * s * s);
    for row in y * s..(y + h) * s {
        let a = 4 * (row * img.width() as usize + x * s);
        mask.extend(img.data()[a..a + 4 * w * s].chunks_exact(4).map(|p| p[3]));
    }
    mask
}
// Of the `margin` columns either side of a letter, keep those its own ink
// runs into. Past a gap is a neighbour.
fn overhang(mask: &mut [u8], pitch: usize, margin: usize) {
    let peak = |mask: &[u8], x: usize| mask[x..].iter().step_by(pitch).copied().max();
    for right in [false, true] {
        let column = |i: usize| if right { pitch - 1 - i } else { i };
        let mut joined = peak(mask, column(margin)) >= Some(128);
        for x in (0..margin).rev().map(column) {
            joined &= peak(mask, x) >= Some(8);
            if !joined {
                mask[x..].iter_mut().step_by(pitch).for_each(|a| *a = 0);
            }
        }
    }
}
#[test]
fn a_letter_keeps_its_own_overhang_only() {
    // Two rows of three margin columns around two of the letter.
    let mut mask = vec![9, 0, 90, 255, 255, 200, 0, 70, 0, 0, 0, 255, 200, 0, 0, 0];
    overhang(&mut mask, 8, 3);
    assert_eq!(
        mask,
        [0, 0, 90, 255, 255, 200, 0, 0, 0, 0, 0, 255, 200, 0, 0, 0]
    );
    // Nothing joins a letter that stops short of its slot.
    let mut mask = vec![90, 0, 255, 0, 90];
    overhang(&mut mask, 5, 1);
    assert_eq!(mask, [0, 0, 255, 0, 0]);
}

/// The first row with ink, and the one after the last.
fn inked(mask: &[u8], pitch: usize) -> Option<[usize; 2]> {
    let ink = |row: &[u8]| row.iter().any(|&a| a > 127);
    let mut rows = mask.chunks_exact(pitch.max(1));
    let first = rows.clone().position(ink)?;
    Some([first, rows.rposition(ink)? + 1])
}

/// The same with the faint rows of a round letter's edge, as parts of one.
fn reach(mask: &[u8], pitch: usize) -> Option<[f32; 2]> {
    let [first, end] = inked(mask, pitch)?;
    let faint = |y: Option<usize>| {
        let row = y.and_then(|y| mask.chunks_exact(pitch).nth(y));
        let peak = row.and_then(|row| row.iter().max()).copied();
        f32::from(peak.unwrap_or(0)) / 255.
    };
    // The outermost full row may not be a whole one either.
    let [top, foot] = [first, end - 1].map(|y| 1. - faint(Some(y)));
    Some([
        first as f32 + top - faint(first.checked_sub(1)),
        end as f32 - foot + faint(Some(end)),
    ])
}

/// Fit the ink between these rows to those.
fn level(mask: &mut [u8], pitch: usize, from: [f32; 2], to: [f32; 2]) {
    if from == to || to[0] >= to[1] {
        return;
    }
    let old = mask.to_vec();
    let rows = old.len() / pitch;
    let part = (from[1] - from[0]) / (to[1] - to[0]);
    for (y, row) in mask.chunks_exact_mut(pitch).enumerate() {
        let at = from[0] + (y as f32 + 0.5 - to[0]) * part - 0.5;
        let at = at.clamp(0., (rows - 1) as f32);
        let (above, share) = (at as usize, at.fract());
        let below = (above + 1).min(rows - 1);
        for (x, a) in row.iter_mut().enumerate() {
            let [up, down] = [above, below].map(|y| f32::from(old[y * pitch + x]));
            *a = (up + (down - up) * share).round() as u8;
        }
    }
}

/// Outlines for signs that a texture pack leaves as they were.
fn signs() -> Vec<FontRef<'static>> {
    [super::MENU_FONT, super::LATIN_FONT]
        .into_iter()
        .filter_map(|font| FontRef::try_from_slice(font).ok())
        .collect()
}

/// Whether a sharper picture only repeats the pixels of the guest's sign.
fn coarse(mask: &[u8], pitch: usize, scale: usize) -> bool {
    let plain = |rows: &[u8]| {
        (0..pitch).step_by(scale).all(|x| {
            let first = rows[x];
            let block = rows.chunks_exact(pitch).flat_map(|r| &r[x..x + scale]);
            block.into_iter().all(|a| *a == first)
        })
    };
    scale > 1 && pitch > 0 && mask.chunks_exact(pitch * scale).all(plain)
}

/// How deep a point lies inside a plain shape that fills a `w` by `h` box, in
/// the box's own pixels, and whether only the rim of the shape is drawn.
fn shape(c: char, [x, y]: [f32; 2], [w, h]: [f32; 2]) -> Option<(f32, bool)> {
    let (across, down) = (x * 2. / w - 1., y * 2. / h - 1.);
    let triangle = |y: f32| {
        let side = (y / h * w / 2. - (x - w / 2.).abs()) * h / h.hypot(w / 2.);
        side.min(h - y)
    };
    let depth = match c {
        '○' | '◯' | '●' => (1. - across.hypot(down)) * w.min(h) / 2.,
        '□' | '■' => x.min(w - x).min(y).min(h - y),
        '△' | '▲' => triangle(y),
        '▽' | '▼' => triangle(h - y),
        '◇' | '◆' => (1. - across.abs() - down.abs()) * w * h / 2. / w.hypot(h),
        '☆' | '★' => {
            // A tenth of a star, from the tip of an arm to the next notch.
            use std::f32::consts::PI;
            let (tip, notch) = (PI / 5., 0.381_966);
            let wide = 2. * (2. * tip).sin();
            let (x, y) = (across * wide / 2., 1. - y / h * (1. + tip.cos()));
            let turn = x.atan2(y).rem_euclid(2. * tip);
            let turn = turn.min(2. * tip - turn);
            let (x, y) = (x.hypot(y) * turn.sin(), x.hypot(y) * turn.cos());
            let (dx, dy) = (notch * tip.sin(), notch * tip.cos() - 1.);
            (dx * (1. - y) + dy * x) / dx.hypot(dy) * w / wide
        }
        _ => return None,
    };
    Some((depth, matches!(c, '○' | '◯' | '□' | '△' | '▽' | '◇' | '☆')))
}

/// Draw a sign anew from its outline, as large and in the same place as the
/// ink in `mask`. Texture packs often leave out all but letters and figures.
fn redraw(mask: &mut [u8], pitch: usize, scale: usize, fonts: &[FontRef], c: char) {
    let inked = |i: &usize| mask[*i] >= 96;
    let (mut l, mut t, mut r, mut b) = (usize::MAX, usize::MAX, 0, 0);
    for i in (0..mask.len()).filter(inked) {
        (l, r) = (l.min(i % pitch), r.max(i % pitch + 1));
        (t, b) = (t.min(i / pitch), b.max(i / pitch + 1));
    }
    if l >= r {
        return;
    }
    let size = [(r - l) as f32, (b - t) as f32];
    if shape(c, [0.; 2], size).is_some() {
        mask.fill(0);
        for (i, a) in mask.iter_mut().enumerate() {
            let (x, y) = (i % pitch, i / pitch);
            if !(l..r).contains(&x) || !(t..b).contains(&y) {
                continue;
            }
            // Sixteen points a pixel, with a rim one guest pixel wide.
            let within = (0..16).filter(|n| {
                let at = [(x - l, n % 4), (y - t, n / 4)];
                let at = at.map(|(v, n)| v as f32 + (n as f32 + 0.5) / 4.);
                shape(c, at, size)
                    .is_some_and(|(deep, rim)| deep > 0. && !(rim && deep > scale as f32))
            });
            *a = (within.count() * 255 / 16) as u8;
        }
        return;
    }
    let known = |f: &&FontRef| f.glyph_id(c).0 != 0;
    let Some(font) = fonts.iter().find(known) else {
        return;
    };
    let id = font.glyph_id(c);
    let Some(outline) = font.outline(id) else {
        return;
    };
    let size = outline.bounds;
    let units = font.height_unscaled();
    let (w, h) = (size.width().abs(), size.height().abs());
    if w == 0. || h == 0. {
        return;
    }
    let scale = ab_glyph::PxScale {
        x: (r - l) as f32 / w * units,
        y: (b - t) as f32 / h * units,
    };
    // Put its corner on a whole pixel, so that it stays as large as it was.
    let [x, y] = [
        size.min.x.min(size.max.x) * scale.x / units,
        size.min.y.max(size.max.y) * scale.y / units,
    ];
    let sign = id.with_scale_and_position(scale, ab_glyph::point(-x, y));
    let Some(sign) = font.outline_glyph(sign) else {
        return;
    };
    mask.fill(0);
    sign.draw(|x, y, part| {
        let (x, y) = (l + x as usize, t + y as usize);
        if x < pitch {
            if let Some(a) = mask.get_mut(y * pitch + x) {
                *a = (part * 255.).round() as u8;
            }
        }
    });
}

#[test]
fn a_sign_of_blown_up_pixels_is_drawn_anew_in_its_place() {
    // A cross of three guest pixels a side, four times as large.
    let blocks = [[255, 0, 255], [0, 255, 0], [255, 0, 255]];
    let mut mask = vec![0u8; 20 * 20];
    for (i, a) in mask.iter_mut().enumerate() {
        let (x, y) = (i % 20 / 4, i / 20 / 4);
        if (1..4).contains(&x) && (1..4).contains(&y) {
            *a = blocks[y - 1][x - 1];
        }
    }
    assert!(coarse(&mask, 20, 4));
    assert!(!coarse(&mask, 20, 1));
    let fonts = signs();
    assert_eq!(fonts.len(), 2);
    let before = mask.clone();
    // It has no picture for this one.
    redraw(&mut mask, 20, 4, &fonts, '\u{e000}');
    assert!(mask == before);
    redraw(&mut mask, 20, 4, &fonts, '×');
    assert!(!coarse(&mask, 20, 4));
    assert!(mask[10 * 20 + 9] > 200);
    let ink = |x: usize, y: usize| mask[y * 20 + x] > 0;
    assert!((0..20).all(|i| !ink(i, 2) && !ink(2, i) && !ink(i, 17) && !ink(17, i)));
    assert!((4..16).any(|y| ink(4, y)) && (4..16).any(|y| ink(15, y)));
}
#[test]
fn plain_shapes_fill_the_box_of_the_blocky_ones() {
    let size = 48;
    for (c, middle) in [
        ('○', false),
        ('●', true),
        ('□', false),
        ('■', true),
        ('△', false),
        ('▲', true),
        ('▽', false),
        ('▼', true),
        ('◇', false),
        ('◆', true),
        ('☆', false),
        ('★', true),
    ] {
        let mut mask = vec![0u8; size * size];
        for (i, a) in mask.iter_mut().enumerate() {
            let inside = |v: usize| (4..44).contains(&v);
            *a = 255 * u8::from(inside(i % size) && inside(i / size));
        }
        redraw(&mut mask, size, 4, &[], c);
        let ink = |x: usize, y: usize| mask[y * size + x] > 0;
        assert_eq!(ink(24, 24), middle, "{c}");
        // It reaches every side of the box, and never leaves it.
        for v in [4, 43] {
            assert!((0..size).any(|n| ink(n, v)), "{c} {v}");
            assert!((0..size).any(|n| ink(v, n)), "{c} {v}");
        }
        for v in [3, 44] {
            assert!((0..size).all(|n| !ink(n, v) && !ink(v, n)), "{c} {v}");
        }
    }
}
impl Face {
    /// Set the sign for "times" with the letter, as the game's own figures do.
    /// It keeps the room the sign takes in a line.
    fn cross(&mut self) {
        let (Some(x), Some(sign)) = (self.glyphs.get(&'x'), self.glyphs.get(&'×')) else {
            return;
        };
        let glyph = Glyph {
            left: sign.left + (sign.width - x.width) / 2,
            advance: sign.advance,
            width: x.width,
            mask: x.mask.clone(),
            scale: x.scale,
            edges: None,
        };
        self.glyphs.insert('×', glyph);
    }

    fn rodin(d: &[u8], pack: Option<&Pack>, codec: Option<&TextCodec>, limit: u32) -> Option<Self> {
        if d.get(..4)? != b"CFNT" || d.get(20..24)? != b"FINF" || *d.get(35)? != 2 {
            return None;
        }
        let t = d.get(word(d, 36)?..)?.get(..24)?;
        let (cw, h) = (t[0] as usize, t[1] as usize);
        let (page, pages) = (word(t, 4)?, half(t, 8)? as usize);
        let (nx, ny, w, ht) = (
            half(t, 12)? as usize,
            half(t, 14)? as usize,
            half(t, 16)? as usize,
            half(t, 18)? as usize,
        );
        if half(t, 10)? != 8
            || !(1..=32).contains(&cw)
            || !(1..=32).contains(&h)
            || nx == 0
            || ny == 0
            || w > 2048
            || ht > 2048
            || w % 8 != 0
            || ht % 8 != 0
            || nx * (cw + 1) > w
            || ny * (h + 1) > ht
            || page != w * ht
        {
            return None;
        }
        let texture = d.get(word(t, 20)?..)?.get(..page.checked_mul(pages)?)?;
        let widths = d.get(word(d, 40)?..)?;
        let (first, last) = (half(widths, 0)?, half(widths, 2)?);
        let mut face = Face {
            h: h as i32,
            ..Self::default()
        };
        let mut next = word(d, 44)?;
        // Only materialize Japanese pages for translated game text.
        let end = if codec.is_some() { 0xeffc } else { 0x81fc };
        // One BCFNT may span many pages, with only a subset replaced.
        // Keep the original advances and bearings for mixed-resolution text.
        let mut sheets = HashMap::new();
        let signs = signs();
        let mut crossed = false;
        // The rows the guest's own capitals take.
        let mut capitals = Vec::new();
        let mut load = |code: u16, id: u16| -> Option<()> {
            if id == 0xffff || !(first..=last).contains(&id) {
                return Some(());
            }
            let c = match code {
                0x20..=0x7e => code as u8 as char,
                0x8140..=0xeffc if code <= end => {
                    let buf = code.to_be_bytes();
                    let (v, bad) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(&buf);
                    if bad {
                        return Some(());
                    }
                    let ch = v.chars().next()?;
                    codec.map_or(ch, |t| t.character(ch))
                }
                _ => return Some(()),
            };
            let meta = widths.get(8 + (id - first) as usize * 3..)?.get(..3)?;
            let (left, g, advance) = (meta[0] as i8, meta[1] as usize, meta[2]);
            if g > cw || advance == 0 || advance > 64 {
                return Some(());
            }
            let n = id as usize;
            let src = texture.get(n / (nx * ny) * page..)?.get(..page)?;
            let (x, y) = (1 + (cw + 1) * (n % nx), 1 + (h + 1) * (n / nx % ny));
            let sheet = sheets.entry(n / (nx * ny)).or_insert_with(|| {
                replacement(pack?, TextureFormat::A8, w as u32, ht as u32, src, limit)
            });
            let (mask, scale) = if let Some(img) = sheet {
                (
                    alpha(&img.pixels, x, y, g, h, img.scale as usize),
                    img.scale as i32,
                )
            } else {
                let mut mask = Vec::with_capacity(g * h);
                for v in y..y + h {
                    for u in x..x + g {
                        mask.push(
                            sample_texel(src, TextureFormat::A8, w as u32, u as u32, v as u32)[3],
                        );
                    }
                }
                (mask, 1)
            };
            if c.is_ascii_uppercase() && scale > 1 && g > 0 {
                let own = |v: usize| {
                    (x..x + g).map(move |u| {
                        sample_texel(src, TextureFormat::A8, w as u32, u as u32, v as u32)[3]
                    })
                };
                let own: Vec<_> = (y..y + h).flat_map(own).collect();
                capitals.push((c, inked(&own, g)));
            }
            let edges = (c.is_ascii_graphic() && g > 0)
                .then(|| bearings(&mask, g as i32 * scale, scale, left, advance));
            // Sharper letters may reach a little past the guest's slot, as Q does.
            let (mut mask, mut left, mut g) = (mask, left, g);
            if let Some(img) = sheet.as_ref().filter(|_| edges.is_some() && x + g < w) {
                let s = img.scale as usize;
                mask = alpha(&img.pixels, x - 1, y, g + 2, h, s);
                overhang(&mut mask, (g + 2) * s, s);
                (left, g) = (left - 1, g + 2);
            }
            let pitch = g * scale as usize;
            let blown_up = coarse(&mask, pitch, scale as usize);
            // The small strike marks a controller's button with it.
            crossed |= blown_up && c == '×' && h > 11;
            if blown_up {
                redraw(&mut mask, pitch, scale as usize, &signs, c);
            }
            face.glyphs.entry(c).or_insert(Glyph {
                edges,
                left: i32::from(left),
                advance: i32::from(advance),
                width: g as i32,
                mask,
                scale,
            });
            Some(())
        };
        for _ in 0..128 {
            if next == 0 {
                break;
            }
            let map = d.get(next..)?;
            next = word(map, 8)?;
            let (a, b, kind) = (half(map, 0)?, half(map, 2)?, half(map, 4)?);
            match kind {
                0 | 1 => {
                    for code in a..=b.min(end) {
                        if code > 126 && code < 0x8140 {
                            continue;
                        }
                        let k = code - a;
                        let id = if kind == 0 {
                            half(map, 12)?.checked_add(k)?
                        } else {
                            half(map, 12 + 2 * k as usize)?
                        };
                        load(code, id)?;
                    }
                }
                2 => {
                    for i in 0..usize::from(half(map, 12)?) {
                        load(half(map, 14 + 4 * i)?, half(map, 16 + 4 * i)?)?;
                    }
                }
                _ => return None,
            }
        }
        if crossed {
            face.cross();
        }
        face.align(&capitals);
        face.glyphs.contains_key(&'A').then_some(face)
    }

    /// Sharper capitals each begin and end a little higher or lower. Those
    /// that are level in the guest's font are here as well, like its H.
    fn align(&mut self, capitals: &[(char, Option<[usize; 2]>)]) {
        let rows = |g: &Glyph| reach(&g.mask, (g.width * g.scale) as usize);
        let own = capitals.iter().find(|k| k.0 == 'H').and_then(|k| k.1);
        let Some((like, scale)) = self
            .glyphs
            .get(&'H')
            .and_then(|g| Some((rows(g)?, g.scale)))
        else {
            return;
        };
        for (c, _) in capitals.iter().filter(|k| own.is_some() && k.1 == own) {
            let Some(g) = self.glyphs.get_mut(c).filter(|g| g.scale == scale) else {
                continue;
            };
            if let Some(from) = rows(g) {
                level(&mut g.mask, (g.width * g.scale) as usize, from, like);
            }
        }
    }

    fn digits(t: &Title, pack: Option<&Pack>, limit: u32) -> Option<Self> {
        let meta = read(t, "tex/NUMBERFONT.ttd")?;
        if meta.get(..4)? != b"201\0" {
            return None;
        }
        let sheet = cached_sheet(t, "NUMBERFONT", "number001", pack, None, limit)?;
        let src = &sheet.pixels;
        let mut face = Face {
            h: 12,
            antialias: true,
            ..Self::default()
        };
        let first = word(&meta, 28)?;
        let signs = signs();
        for (index, c) in "0123456789+-,×?/%:".chars().enumerate() {
            let p = meta.get(first + 20 * index..)?;
            let (x, y, w, h) = (
                half(p, 0)? as usize,
                half(p, 2)? as usize,
                half(p, 4)? as usize,
                half(p, 6)? as usize,
            );
            if !(1..=7).contains(&w)
                || h != 12
                || (x + w) * sheet.scale as usize > src.width() as usize
                || (y + h) * sheet.scale as usize > src.height() as usize
            {
                return None;
            }
            let scale = sheet.scale as usize;
            let mut mask = alpha(src, x, y, w, h, scale);
            if coarse(&mask, w * scale, scale) {
                redraw(&mut mask, w * scale, scale, &signs, c);
            }
            face.glyphs.insert(
                c,
                Glyph {
                    left: 0,
                    advance: w as i32,
                    width: w as i32,
                    mask,
                    scale: sheet.scale as i32,
                    edges: None,
                },
            );
        }
        Some(face)
    }
    // Use the same fractional advances for fitting and painting. Keep the
    // original spacing around number columns, explicit padding and CJK.
    fn run<'a>(
        &'a self,
        s: &'a str,
        smooth: bool,
    ) -> impl Iterator<Item = Option<(&'a Glyph, f32)>> {
        let mut last = None;
        let mut space = None;
        s.chars().map(move |c| {
            let g = self.glyphs.get(&c)?;
            if !smooth {
                return Some((g, 0.));
            }
            if c == ' ' && space.is_none() {
                space = Some(g.advance as f32);
                return Some((g, 0.));
            }
            let shift = match (last, g.edges) {
                (Some((prev, right)), Some([left, _])) => {
                    tracking(prev, c, self.h as f32, right + left, space)
                }
                _ => 0.,
            };
            last = g.edges.map(|[_, right]| (c, right));
            space = None;
            Some((g, shift))
        })
    }
    /// Where the letters begin and end in their cells, from 0 to 1.
    fn ink(&self, s: &str) -> Option<[f32; 2]> {
        let mut ends: Option<[f32; 2]> = None;
        for c in s.chars() {
            let g = self.glyphs.get(&c)?;
            let pitch = (g.width * g.scale).max(1) as usize;
            let rows = (self.h * g.scale) as f32;
            let inked = |row: &[u8]| row.iter().any(|&a| a > 127);
            let mut lines = g.mask.chunks_exact(pitch);
            let Some(first) = lines.clone().position(inked) else {
                continue;
            };
            let last = lines.rposition(inked).unwrap_or(first);
            let [top, bottom] = [first, last + 1].map(|n| n as f32 / rows);
            let [from, to] = ends.unwrap_or([top, bottom]);
            ends = Some([from.min(top), to.max(bottom)]);
        }
        ends
    }
    fn span(&self, s: &str, smooth: bool) -> Option<f32> {
        self.run(s, smooth).try_fold(0., |x, k| {
            let (g, adjust) = k?;
            Some(x + adjust + g.advance as f32)
        })
    }
    fn paint(
        &self,
        dst: &mut impl Surface,
        [x, y, w, h]: Box2,
        color: u32,
        s: &str,
        align: f32,
        smooth: bool,
    ) -> bool {
        self.set(dst, [x, y, w, h], color, s, align, [smooth; 2], 1.)
    }
    // `tracked` closes the gaps between letters. `spread` widens the
    // advances alone, for a page that is wider than the guest's.
    #[allow(clippy::too_many_arguments)]
    fn set(
        &self,
        dst: &mut impl Surface,
        bounds: Box2,
        color: u32,
        s: &str,
        align: f32,
        [smooth, tracked]: [bool; 2],
        spread: f32,
    ) -> bool {
        let (dst, grid) = dst.parts();
        let [x, y, w, h] = grid.line(bounds);
        // The fine sheet has the same advances.
        if let Some(fine) = self.fine.as_ref().filter(|_| grid.zoom > 1.) {
            if h as f32 >= self.h as f32 * 2.4 {
                return fine.set(
                    dst,
                    [x, y, w, h],
                    color,
                    s,
                    align,
                    [smooth, tracked],
                    spread,
                );
            }
        }
        let Some(width) = self.span(s, tracked).map(|w| w * spread) else {
            return false;
        };
        if w <= 0 || h <= 0 || width == 0. || self.h == 0 {
            return true;
        }
        let scale = (h as f32 / self.h as f32).min(w as f32 / width);
        let stride = dst.width() as i32;
        let bottom = (y + h).min(dst.height() as i32);
        let pixels = dst.data_mut();
        let [_, r, g, b] = color.to_be_bytes();
        let mut cursor = x as f32 + (w as f32 - width * scale) * align.clamp(0., 1.);
        let top = y as f32 + (h as f32 - self.h as f32 * scale) * 0.5;
        // span already checked the entire run, including fallback glyphs.
        for (gl, adjust) in self.run(s, tracked).flatten() {
            cursor += adjust * scale;
            let room = gl.advance as f32 * (spread - 1.);
            let l = cursor + (gl.left as f32 + room * 0.5) * scale;
            cursor += (gl.advance as f32 + room) * scale;
            if gl.width == 0 {
                continue;
            }
            // The fine sheet needs no averaging near its own size.
            let averaged = self.antialias && (gl.scale < 4 || scale < 0.7 * gl.scale as f32);
            let filtered =
                (smooth && (gl.edges.is_some() || gl.scale > 1)) || (self.antialias && !averaged);
            let bleed = i32::from(filtered || self.antialias);
            let x0 = (l.round() as i32 - bleed).max(0).max(x);
            let x1 = ((l + gl.width as f32 * scale).round() as i32 + bleed)
                .min(stride)
                .min(x + w);
            let y0 = (top.round() as i32).max(0).max(y);
            let y1 = ((top + self.h as f32 * scale).round() as i32).min(bottom);
            if x0 >= x1 || y0 >= y1 {
                continue;
            }
            let sample_scale = scale / gl.scale as f32;
            let pitch = gl.width * gl.scale;
            for dy in y0..y1 {
                let v = (((dy as f32 + 0.5 - top) / sample_scale) as i32)
                    .clamp(0, self.h * gl.scale - 1);
                let row = &gl.mask[(v * pitch) as usize..];
                let off = ((dy * stride + x0) * 4) as usize;
                for (dx, p) in (x0..x1).zip(pixels[off..].chunks_exact_mut(4)) {
                    let u = (dx as f32 + 0.5 - l) / sample_scale;
                    let a = if averaged {
                        // Sixteen samples across the pixel.
                        let sum: u16 = (0..16)
                            .map(|n| {
                                let ox = ((n % 4) as f32 + 0.5) / 4.;
                                let oy = ((n / 4) as f32 + 0.5) / 4.;
                                gl.coverage(
                                    pitch,
                                    (dx as f32 + ox - l) / sample_scale - 0.5,
                                    (dy as f32 + oy - top) / sample_scale - 0.5,
                                )
                            })
                            .sum();
                        sum / 16
                    } else if filtered {
                        gl.coverage(pitch, u - 0.5, (dy as f32 + 0.5 - top) / sample_scale - 0.5)
                    } else {
                        u16::from(row[(u as i32).clamp(0, pitch - 1) as usize])
                    };
                    if a == 0 {
                        continue;
                    }
                    for (d, s) in p.iter_mut().zip([r, g, b, 255]) {
                        *d = ((u16::from(s) * a + u16::from(*d) * (255 - a) + 127) / 255) as u8;
                    }
                }
            }
        }
        true
    }
}

impl Ui {
    pub fn smooth_fonts(&mut self, enabled: bool) {
        self.hints_changed |= self.iv_font.smooth != enabled;
        self.iv_font.smooth = enabled;
    }
    pub(super) fn iv_name(&mut self, b: Box2, c: u32, s: &str, align: f32) {
        if !self
            .iv_font
            .small
            .paint(&mut self.canvas, b, c, s, align, self.iv_font.smooth)
        {
            self.fallback(b, c, b[3] as f32, s, align)
        }
    }
    /// The title of a list in the middle of its band. Like the lower screen
    /// it is set twice, a little apart, which makes it bold.
    pub(super) fn iv_title(&mut self, [x, y, w, h]: Box2, c: u32, s: &str) {
        for aside in [0, 1] {
            self.iv_name([x + aside, y, w - 1, h], c, s, 0.5);
        }
    }
    pub(super) fn iv_number(&mut self, b: Box2, c: u32, s: &str, align: f32) {
        if !self
            .iv_font
            .figures
            .paint(&mut self.canvas, b, c, s, align, false)
        {
            self.iv_name(b, c, s, align)
        }
    }
    /// A line as the lower screen sets it: its own strike and advances.
    pub(super) fn iv_strike(
        &mut self,
        b: Box2,
        c: u32,
        s: &str,
        align: f32,
        strike: Strike,
        spread: f32,
    ) {
        let translated = self
            .strings
            .as_ref()
            .filter(|_| strike != Strike::Figures && (self.translate || s.contains('\x1f')))
            .map(|t| t.get(crate::i18n::binding(s)).into_owned());
        let s = translated.as_deref().unwrap_or(s);
        let (face, smooth) = match strike {
            Strike::Small => (&self.iv_font.small, self.iv_font.smooth),
            Strike::Text => (&self.iv_font.text, self.iv_font.smooth),
            Strike::Figures => (&self.iv_font.figures, false),
        };
        if !face.set(&mut self.canvas, b, c, s, align, [smooth, false], spread) {
            self.fallback(b, c, b[3] as f32, s, align)
        }
    }
    /// The name of a button, as tall as the box and with its letters in the
    /// middle. One that is too long gets narrower letters, not smaller ones.
    pub(super) fn iv_narrow(&mut self, mut b: Box2, c: u32, s: &str) {
        let translated = self
            .strings
            .as_ref()
            .filter(|_| self.translate || s.contains('\x1f'))
            .map(|t| t.get(crate::i18n::binding(s)).into_owned());
        let shown = translated.as_deref().unwrap_or(s);
        b[1] += self.iv_font.lowered(shown, b[3]);
        let zoom = self.canvas.zoom;
        let tall = (b[3] as f32 * zoom).round() as i32;
        let wide = self.iv_font.text_width(shown, tall);
        let long = wide.filter(|w| *w as f32 > b[2] as f32 * zoom);
        let sheet = long.and_then(|w| tiny_skia::Pixmap::new(w as u32, tall.max(1) as u32));
        let Some(mut sheet) = sheet else {
            return self.iv_text(b, c, s, 0.5);
        };
        let area = [0, 0, sheet.width() as i32, tall];
        let (face, smooth) = (&self.iv_font.text, self.iv_font.smooth);
        let face = match &face.fine {
            Some(fine) if tall as f32 >= face.h as f32 * 2.4 => fine,
            _ => face,
        };
        if face.paint(&mut sheet, area, c, shown, 0., smooth) {
            crate::iv_art::blit(&mut self.canvas, &sheet, b, 1.);
        } else {
            self.iv_text(b, c, s, 0.5);
        }
    }
    pub(super) fn iv_text(&mut self, b: Box2, c: u32, s: &str, align: f32) {
        let translated = self
            .strings
            .as_ref()
            .filter(|_| self.translate || s.contains('\x1f'))
            .map(|t| t.get(crate::i18n::binding(s)).into_owned());
        let s = translated.as_deref().unwrap_or(s);
        if !self
            .iv_font
            .text
            .paint(&mut self.canvas, b, c, s, align, self.iv_font.smooth)
        {
            self.fallback(b, c, b[3] as f32, s, align)
        }
    }
}

impl Fonts {
    pub(super) fn text_width(&self, s: &str, height: i32) -> Option<i32> {
        let w = self.text.span(s, self.smooth)?;
        if !self.smooth {
            return (w as i32 * height).checked_div(self.text.h);
        }
        (self.text.h > 0).then(|| (w * height as f32 / self.text.h as f32).ceil() as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letter(advance: i32, edges: Option<[f32; 2]>) -> Glyph {
        Glyph {
            left: 0,
            width: 2,
            advance,
            scale: 1,
            mask: vec![255, 0, 0, 255],
            edges,
        }
    }
    #[test]
    fn ink_edges_include_bearing_and_partial_coverage_at_both_resolutions() {
        assert_eq!(bearings(&[0, 255, 255, 0], 4, 1, 1, 7), [2., 3.]);
        assert_eq!(
            bearings(&[0, 0, 255, 255, 255, 255, 0, 0], 8, 2, 1, 7),
            [2., 3.]
        );
        let [left, right] = bearings(&[128, 255, 192], 3, 1, 0, 4);
        assert!((left - 0.5).abs() < 0.01 && (right - 1.25).abs() < 0.01);
    }
    #[test]
    fn capitals_that_are_level_on_the_lower_screen_are_level_in_a_pack() {
        // Twelve rows, one wide, with ink in these.
        let tall = |rows: std::ops::Range<usize>, scale| Glyph {
            mask: (0..12).map(|y| u8::from(rows.contains(&y)) * 255).collect(),
            width: 1,
            scale,
            ..letter(2, None)
        };
        let mut f = Face {
            h: 12,
            ..Default::default()
        };
        for (c, rows) in [('H', 3..10), ('S', 1..9), ('K', 3..10), ('Q', 1..11)] {
            f.glyphs.insert(c, tall(rows, 1));
        }
        f.glyphs.insert('O', tall(1..9, 2));
        let level = Some([2, 9]);
        f.align(&[
            ('S', level),
            ('Q', Some([2, 10])),
            ('O', level),
            ('H', level),
            ('K', level),
        ]);
        let rows = |c| inked(&f.glyphs[&c].mask, 1).unwrap();
        assert_eq!(['H', 'S', 'K'].map(rows), [[3, 10]; 3]);
        // A faint row above counts for the part of it that shows.
        assert_eq!(reach(&[0, 51, 255, 255, 204, 0], 1), Some([1.8, 4.8]));
        // One with a tail stays, and so does a picture of another size.
        assert_eq!(rows('Q'), [1, 11]);
        assert_eq!(inked(&f.glyphs[&'O'].mask, 2), Some([0, 5]));
    }

    #[test]
    fn the_capitals_of_a_button_are_in_the_middle_of_it() {
        // Ten rows a cell, of which these have ink, in cells two wide.
        let inked = |rows: std::ops::Range<usize>, edges| Glyph {
            mask: (0..20)
                .map(|i| u8::from(rows.contains(&(i / 2))) * 255)
                .collect(),
            width: 2,
            scale: 1,
            ..letter(3, Some(edges))
        };
        let mut fonts = Fonts::default();
        (fonts.text.h, fonts.small.h) = (10, 10);
        for (c, rows) in [('H', 1..7), ('M', 1..7), ('p', 3..9), ('字', 0..10)] {
            fonts.text.glyphs.insert(c, inked(rows, [0.; 2]));
        }
        // A tenth of the cell too high, whichever letters the word has.
        assert_eq!(fonts.lowered("H", 30), 3);
        assert_eq!(fonts.lowered("Mp", 30), 3);
        // One that fills its cell stays, and so does one without a glyph.
        assert_eq!(fonts.lowered("字", 30), 0);
        assert_eq!(fonts.lowered("字語", 30), 0);
        fonts.small.glyphs.insert('E', inked(1..7, [1., 2.]));
        fonts.small.glyphs.insert('O', inked(1..7, [1., 1.]));
        assert_eq!(fonts.evened("E", 20), 1);
        assert_eq!(fonts.evened("O", 20), 0);
        assert_eq!(fonts.evened("△", 20), 0);
    }

    #[test]
    fn tracking_follows_the_pair_and_preserves_deliberate_padding() {
        let mut f = Face {
            h: 15,
            ..Default::default()
        };
        for c in ['W', 'a', 'l', '1'] {
            f.glyphs.insert(c, letter(8, Some([0., 2.])));
        }
        f.glyphs.insert(' ', letter(5, None));
        f.glyphs.insert('字', letter(15, None));
        assert_eq!(f.span("Wa", false), Some(16.));
        assert!(f.span("Wa", true).unwrap() < f.span("ll", true).unwrap());
        assert!(f.span("a W", true).unwrap() < 21.);
        assert_eq!(f.span("a  W", true), Some(26.));
        assert_eq!(f.span("11字a", true), Some(39.));
        assert_eq!(f.span("W?", true), None);
        // Stems need more between them than letters that are open there.
        let gap = |a, b| 2. + tracking(a, b, 11., 2., None);
        assert!(gap('I', 'L') > gap('S', 'K') && gap('S', 'K') > gap('L', 'L'));
        assert_eq!(gap('K', 'I'), gap('L', 'S'));
    }
    #[test]
    fn the_sign_for_times_is_the_letter_in_its_place() {
        let mut f = Face {
            h: 2,
            ..Default::default()
        };
        f.cross();
        f.glyphs.insert('x', letter(3, Some([0., 1.])));
        f.glyphs.insert(
            '×',
            Glyph {
                width: 4,
                left: 1,
                mask: vec![9; 8],
                ..letter(7, None)
            },
        );
        f.cross();
        let sign = &f.glyphs[&'×'];
        assert_eq!((sign.left, sign.width, sign.advance), (2, 2, 7));
        assert!(sign.mask == f.glyphs[&'x'].mask && sign.edges.is_none());
    }
    #[test]
    fn alpha_filter_respects_transparent_neighbours_at_the_cell_edges() {
        let g = letter(3, Some([0., 1.]));
        assert_eq!(g.coverage(2, 0., 0.), 255);
        assert_eq!(g.coverage(2, 1., 0.), 0);
        assert_eq!(g.coverage(2, 2., 0.), 0);
        assert_eq!(g.coverage(2, 0., -1.), 0);
        assert!((110..150).contains(&g.coverage(2, 0.5, 0.)));
    }
    #[test]
    fn unknown_glyph_does_not_partially_paint_and_draw_stays_inside_the_box() {
        let mut f = Face {
            h: 2,
            ..Default::default()
        };
        f.glyphs.insert('A', letter(3, Some([0., 1.])));
        let mut p = Pixmap::new(16, 10).unwrap();
        let b = [2, 1, 10, 6];
        assert!(!f.paint(&mut p, b, 0xffffff, "AZ", 0., true));
        assert!(p.data().iter().all(|b| *b == 0));
        assert!(f.paint(&mut p, b, 0xffffff, "AAA", 0.5, true));
        assert!(p.data().iter().any(|b| *b != 0));
        for (i, pixel) in p.pixels().iter().enumerate() {
            if pixel.alpha() > 0 {
                assert!((2..12).contains(&(i % 16)) && (1..7).contains(&(i / 16)));
            }
        }
    }
}
