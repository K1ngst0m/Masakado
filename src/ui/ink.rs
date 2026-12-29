//! Decode the USA title's Rodin A8 pages and battle number tiles once.
//! The sheet and metrics come from the mounted game, including replacements.
use super::surface::Surface;
use super::{Box2, Ui};
use crate::iv_art::{cached_sheet, read, replacement};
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
        _ => 0.088,
    };
    (fraction * height - gap).clamp(-0.85, 0.52)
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
impl Face {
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
        face.glyphs.contains_key(&'A').then_some(face)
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
            let mask = alpha(src, x, y, w, h, sheet.scale as usize);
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
            let filtered = (smooth && gl.edges.is_some()) || (self.antialias && !averaged);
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
