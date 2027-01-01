//! IV USA artwork, read from the current title. No framebuffer dependency.
use std::collections::HashMap;
use std::sync::Arc;
use tiny_skia::{FilterQuality, IntRect, Pixmap, PixmapPaint, Transform};
use zakuro_fs::Title;
use zakuro_gpu::pack::Pack;
use zakuro_gpu::texture::TextureFormat;

fn word(d: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(d[i..i + 4].try_into().unwrap())
}
fn half(d: &[u8], i: usize) -> u16 {
    u16::from_le_bytes(d[i..i + 2].try_into().unwrap())
}
pub use mido::art::decompress;
pub(crate) use mido::art::{read, texture};
use mido::{art::premultiply, cache::Assets};
struct Sheet<'a> {
    name: &'a str,
    entries: &'a [u8],
}
fn sheet(d: &[u8], group: u16) -> Option<Sheet<'_>> {
    if d.len() < 48 || d.get(..4)? != b"201\0" || group as u32 >= word(d, 40) {
        return None;
    }
    let index = word(d, 36) as usize;
    let g = d.get(index + group as usize * 16..)?.get(..16)?;
    let start = word(g, 0) as usize;
    let end = if d.get(4..12) == Some(b"stbustup") {
        start + g[12] as usize
    } else if group as u32 + 1 < word(d, 40) {
        word(d.get(index + group as usize * 16 + 16..)?.get(..4)?, 0) as usize
    } else {
        word(d, 32) as usize
    };
    if end > word(d, 32) as usize || start >= end {
        return None;
    }
    let entries = d
        .get(word(d, 28) as usize..index)?
        .get(20 * start..20 * end)?;
    let s = d.get(word(d, 44) as usize + word(g, 8) as usize..)?;
    let name = std::str::from_utf8(s.get(..s.iter().position(|v| *v == 0)?)?).ok()?;
    if !name
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return None;
    }
    Some(Sheet { name, entries })
}
// Crops and origin flags in the TTD always use the original grid, even
// when different groups of one bank have different replacement scales.
pub(crate) struct SheetImage {
    pub pixels: Pixmap,
    pub scale: u32,
}

impl SheetImage {
    pub fn crop(&self, x: u32, y: u32, w: u32, h: u32) -> Option<Pixmap> {
        let [x, y, w, h] = [x, y, w, h].map(|v| v * self.scale);
        if x + w > self.pixels.width() || y + h > self.pixels.height() {
            return None;
        }
        self.pixels
            .clone_rect(IntRect::from_xywh(x as i32, y as i32, w, h)?)
    }
}

// Use the pack's Citra hash, category filtering, alpha-aware mipmaps and
// orientation. Never infer identities from file names or decode a second PNG.
pub(crate) fn replacement(
    pack: &Pack,
    fmt: TextureFormat,
    w: u32,
    h: u32,
    pixels: &[u8],
    max_scale: u32,
) -> Option<SheetImage> {
    let material = pack.find(pixels, fmt, w, h, &mut Vec::new())?;
    let image = pack.ui_picture(&material, 2048)?;
    let level = image.levels.iter().find(|l| l.width <= w * max_scale)?;
    let scale = level.width.checked_div(w)?;
    if scale == 0 || level.width != w * scale || level.height != h * scale {
        return None;
    }
    let mut img = Pixmap::new(level.width, level.height)?;
    let len = img.data().len();
    img.data_mut()
        .copy_from_slice(image.texels.get(level.offset..level.offset + len)?);
    premultiply(img.data_mut().as_chunks_mut::<4>().0);
    log::debug!(
        "UI replacement {:016X} {w}x{h} at {scale}x",
        material.hash()
    );
    Some(SheetImage { pixels: img, scale })
}

pub(crate) fn sheet_image(
    t: &Title,
    bank: &str,
    name: &str,
    pack: Option<&Pack>,
) -> Option<SheetImage> {
    cached_sheet(t, bank, name, pack, None, samples(bank))
}
// The window shows most art at up to four pixels a texel. The busts of other
// pages than battle are smaller, and there are many of them.
fn samples(bank: &str) -> u32 {
    if bank == "stbustup" {
        2
    } else {
        4
    }
}
pub(crate) fn cached_sheet(
    t: &Title,
    bank: &str,
    name: &str,
    pack: Option<&Pack>,
    cache: Option<&Assets>,
    limit: u32,
) -> Option<SheetImage> {
    for ext in ["stex", "cmp"] {
        let path = format!("tex/stex/{bank}/{name}.{ext}");
        if let Some(mut d) = read(t, &path) {
            if let Some(pack) = pack {
                if d.first() == Some(&17) {
                    d = decompress(&d)?;
                }
                let (fmt, w, h, pixels) = texture(&d)?;
                if let Some(img) = replacement(pack, fmt, w, h, pixels, limit) {
                    return Some(img);
                }
            }
            let (w, h, bytes) = mido::art::decode_sheet(&d, cache.map(|a| (a, path.as_str())))?;
            return Some(SheetImage {
                pixels: Pixmap::from_vec(bytes, tiny_skia::IntSize::from_wh(w, h)?)?,
                scale: 1,
            });
        }
    }
    None
}

use crate::ui::Surface;
type Box2 = [i32; 4];
fn tile(p: &SheetImage, r: &[u8]) -> Option<Pixmap> {
    r.get(..8)?;
    let [x, y, w, h] = [0, 2, 4, 6].map(|i| half(r, i));
    let mut out = p.crop(x.into(), y.into(), (w & 0x7fff).into(), (h & 0x7fff).into())?;
    let (width, height) = (out.width(), out.height());
    if w & 0x8000 != 0 {
        for row in out.pixels_mut().chunks_exact_mut(width as usize) {
            row.reverse()
        }
    }
    if h & 0x8000 != 0 {
        let split = width as usize;
        for i in 0..split * (height as usize / 2) {
            out.pixels_mut()
                .swap(i, (height as usize - 1 - i / split) * split + i % split)
        }
    }
    Some(out)
}
pub(crate) fn tint_vertical(img: &mut Pixmap, top: [u8; 3], bottom: [u8; 3]) {
    let denom = img.height() * 2;
    let stride = img.width() as usize * 4;
    for (row, bytes) in img.data_mut().chunks_exact_mut(stride).enumerate() {
        let t = row as u32 * 2 + 1;
        for px in bytes.chunks_exact_mut(4) {
            for c in 0..3 {
                let tint = u32::from(top[c]) * (denom - t) + u32::from(bottom[c]) * t;
                px[c] = ((u32::from(px[c]) * tint + denom * 255 / 2) / (denom * 255)) as u8;
            }
        }
    }
}
/// Kept apart from the game's own numbers: its "Party" in black, and the two
/// empty gauges of a card, each as its label, its middle and its end.
pub(crate) const DARK_PARTY: u16 = 400;
pub(crate) const GAUGES: u16 = 401;

fn gauge_parts(sheet: &Pixmap) -> [Option<Pixmap>; 6] {
    // The sheet is 45 by 19.
    let x = |v: u32| (sheet.width() * v / 45) as i32;
    let y = |v: u32| (sheet.height() * v / 19) as i32;
    std::array::from_fn(|i| {
        let (l, r) = [(0, 16), (16, 40), (40, 45)][i % 3];
        let (t, b) = [(0, 10), (10, 19)][i / 3];
        let size = [x(r) - x(l), y(b) - y(t)].map(|v| v as u32);
        sheet.clone_rect(IntRect::from_xywh(x(l), y(t), size[0], size[1])?)
    })
}

/// Removes the foot of the picture above, which reaches into "Active" in the
/// sharper sheet.
fn clear_top(img: &mut Pixmap) {
    let rows = img.height() as usize / 28;
    let stride = img.width() as usize * 4;
    img.data_mut()[..rows * stride].fill(0);
}

pub(crate) fn tint(mut img: Pixmap, tone: [u8; 3]) -> Pixmap {
    for px in img.data_mut().chunks_exact_mut(4) {
        for (c, k) in px[..3].iter_mut().zip(tone) {
            *c = ((u16::from(*c) * u16::from(k) + 127) / 255) as u8;
        }
    }
    img
}
#[cfg(target_arch = "x86_64")]
use mido::art::sample_pairs;
use mido::art::{over, taps, UNIT};
// The same clamped bilinear taps and nearest-even rounding as Dagda scaled.rs.
// Small command tiles do not need a raster pipeline or a transformed path.
fn scaled(
    dst: &mut Pixmap,
    src: &Pixmap,
    transform: Transform,
    alpha: f32,
    [x, y, w, h]: Box2,
) -> bool {
    if transform.is_translate() || transform.is_identity() {
        return false;
    }
    let Some(inv) = transform.invert() else {
        return false;
    };
    let left = x.max(0) as usize;
    let top = y.max(0) as usize;
    let right = x.saturating_add(w).clamp(0, dst.width() as i32) as usize;
    let bottom = y.saturating_add(h).clamp(0, dst.height() as i32) as usize;
    if right <= left || bottom <= top {
        return true;
    }
    let pitch = src.width() as usize;
    let stride = dst.width() as usize;
    let input = src.data().as_chunks::<4>().0;
    let output = dst.data_mut().as_chunks_mut::<4>().0;

    let cols: Vec<_> = (left..right)
        .map(|i| taps(i, src.width(), inv.sx, inv.tx))
        .collect();
    let vector = {
        #[cfg(target_arch = "x86_64")]
        {
            std::is_x86_feature_detected!("avx2")
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            false
        }
    };
    for j in top..bottom {
        let ys = taps(j, src.height(), inv.sy, inv.ty);
        let row = &mut output[j * stride + left..j * stride + right];
        if vector {
            #[cfg(target_arch = "x86_64")]
            // SAFETY: AVX2 was detected. All taps are clamped before sampling.
            unsafe {
                sample_pairs::<false>(input, pitch, &cols, ys, row, &mut [], alpha)
            };
            continue;
        }
        for (pixel, xs) in row.iter_mut().zip(&cols) {
            let mut color = [0.; 4];
            for (r, wy) in ys {
                for &(i, wx) in xs {
                    let c = input[r * pitch + i];
                    for k in 0..4 {
                        color[k] += (wx * wy) * (c[k] as f32 * UNIT);
                    }
                }
            }
            over(pixel, color, alpha);
        }
    }
    true
}

// The top of a picture `full` rows tall, clipped to the area. The scale stays
// put while the area grows, so the picture doesn't shimmer.
pub(crate) fn blit_top(dst: &mut impl Surface, src: &Pixmap, area: Box2, full: i32) {
    let (dst, grid) = dst.parts();
    let [x, y, w, h] = grid.place(area);
    let transform = Transform::from_row(
        w as f32 / src.width() as f32,
        0.,
        0.,
        full as f32 * grid.zoom / src.height() as f32,
        x as f32,
        y as f32,
    );
    if !scaled(dst, src, transform, 1., [x, y, w, h]) {
        // It is that size already.
        lay(dst, src, [x, y], h);
    }
}

/// Lays the first rows of a picture down at its own size, over what is there.
fn lay(dst: &mut Pixmap, src: &Pixmap, [x, y]: [i32; 2], rows: i32) {
    let (width, height) = (dst.width() as i32, dst.height() as i32);
    let rows = rows.min(src.height() as i32);
    let (left, right) = (x.max(0), (x + src.width() as i32).min(width));
    if left >= right {
        return;
    }
    let (stride, pitch) = (4 * width as usize, 4 * src.width() as usize);
    let wide = 4 * (right - left) as usize;
    for row in y.max(0)..(y + rows).min(height) {
        let to = row as usize * stride + 4 * left as usize;
        let from = (row - y) as usize * pitch + 4 * (left - x) as usize;
        let to = dst.data_mut()[to..to + wide].as_chunks_mut::<4>().0;
        for (px, s) in to
            .iter_mut()
            .zip(src.data()[from..from + wide].as_chunks::<4>().0)
        {
            match s[3] {
                255 => *px = *s,
                0 => (),
                a => {
                    let rest = 255 - u16::from(a);
                    for (c, s) in px.iter_mut().zip(s) {
                        *c = s.saturating_add(((u16::from(*c) * rest + 127) / 255) as u8);
                    }
                }
            }
        }
    }
}

/// A picture of even size at half of it, for a canvas too coarse to skip
/// through all of it.
pub(crate) fn halved(src: &Pixmap) -> Option<Pixmap> {
    let mut out = Pixmap::new(src.width() / 2, src.height() / 2)?;
    let stride = src.width() as usize * 4;
    let rows = src.data().chunks_exact(2 * stride);
    for (to, from) in out.data_mut().chunks_exact_mut(stride / 2).zip(rows) {
        let (upper, lower) = from.split_at(stride);
        let pairs = upper.chunks_exact(8).zip(lower.chunks_exact(8));
        for (px, (a, b)) in to.chunks_exact_mut(4).zip(pairs) {
            for c in 0..4 {
                let sum = [a[c], a[c + 4], b[c], b[c + 4]].map(u16::from);
                px[c] = ((sum.iter().sum::<u16>() + 2) / 4) as u8;
            }
        }
    }
    Some(out)
}

/// Labels and digits of a battle, which are small on a coarse canvas. Taps two
/// texels apart would miss some of their lines.
fn blit_small(dst: &mut impl Surface, src: &Pixmap, area: Box2, opacity: f32) -> bool {
    let [_, _, w, h] = dst.parts().1.place(area);
    let [wide, high] = [src.width(), src.height()].map(|v| v as i32);
    if w > 0 && h > 0 && wide >= 2 * w && high >= 2 * h && wide % 2 == 0 && high % 2 == 0 {
        if let Some(half) = halved(src) {
            return blit(dst, &half, area, opacity);
        }
    }
    blit(dst, src, area, opacity)
}

pub(crate) fn blit(dst: &mut impl Surface, src: &Pixmap, area: Box2, opacity: f32) -> bool {
    let (dst, grid) = dst.parts();
    let [x, y, w, h] = grid.place(area);
    if w <= 0 || h <= 0 || !opacity.is_finite() {
        return false;
    }
    let transform = Transform::from_row(
        w as f32 / src.width() as f32,
        0.,
        0.,
        h as f32 / src.height() as f32,
        x as f32,
        y as f32,
    );
    if scaled(dst, src, transform, opacity.clamp(0., 1.), [x, y, w, h]) {
        return true;
    }
    dst.draw_pixmap(
        0,
        0,
        src.as_ref(),
        &PixmapPaint {
            opacity: opacity.clamp(0., 1.),
            quality: FilterQuality::Bilinear,
            ..Default::default()
        },
        transform,
        None,
    );
    true
}
fn models(t: &Title) -> Option<HashMap<u16, u16>> {
    let d = read(t, "battle/NKMBaseTable.tbb")?;
    if d.len() < 16 || d.get(..4)? != b"TBCR" {
        return None;
    }
    let start = word(&d, 4) as usize + word(&d, 12) as usize;
    let tbl = d.get(start..)?;
    if tbl.len() < 16 || tbl.get(..4)? != b"TBL1" || word(tbl, 8) != 148 || word(tbl, 12) != 16 {
        return None;
    }
    let mut map = HashMap::new();
    for rec in tbl.get(16..16 + word(tbl, 4) as usize)?.chunks_exact(148) {
        if let Some(key) = half(rec, 144).checked_add(1) {
            map.insert(half(rec, 0), key);
        }
    }
    map.insert(0, 0);
    Some(map)
}
// GuestParamData advertises an 84-byte stat block. The USA records also
// carry an eight-byte trailer whose final halfword selects the bust and eye.
fn guest_face(data: &[u8], section: usize) -> Option<u16> {
    if data.get(..4)? != b"TBCR" || section >= word(data.get(..12)?, 8) as usize {
        return None;
    }
    let offset = 12 + section * 4;
    let pos =
        (word(data, 4) as usize).checked_add(word(data.get(..offset + 4)?, offset) as usize)?;
    let row = data.get(pos..)?.get(..108)?;
    let bytes = word(row, 4);
    if &row[..4] != b"TBL1" || word(row, 8) != 84 || bytes < 92 || !bytes.is_multiple_of(92) {
        return None;
    }
    half(row, 16 + 90).checked_add(1)
}

#[derive(Default)]
pub struct Atlas {
    pub(crate) pack: Option<Arc<Pack>>,
    guest_faces: HashMap<u16, u16>,
    eyes: Vec<Option<Pixmap>>,
    /// What the bars beside a portrait are cut from.
    bars: [Option<SheetImage>; 4],
    sprites: HashMap<&'static str, HashMap<(u16, u16), Pixmap>>,
    captions: HashMap<(&'static str, bool), [u16; 2]>,
    commands: HashMap<(&'static str, bool), [Pixmap; 2]>,
    bust: Vec<u8>,
    models: HashMap<u16, u16>,
    portraits: HashMap<u16, Option<Pixmap>>,
    /// Finer ones for the battle cards, which the window shows larger than
    /// the canvas does.
    card_faces: HashMap<u16, Option<Pixmap>>,
    afflicted: HashMap<(u16, [u8; 3]), Pixmap>,
}
impl Atlas {
    pub(crate) fn bars(&self, sheet: usize) -> Option<&SheetImage> {
        self.bars.get(sheet)?.as_ref()
    }

    /// Whether they are any finer than what the game draws itself.
    pub(crate) fn has_bars(&self) -> bool {
        self.bars
            .iter()
            .all(|v| v.as_ref().is_some_and(|v| v.scale > 1))
    }

    pub(crate) fn hd_eyes(&self) -> bool {
        self.eyes.iter().flatten().any(|img| img.width() > 32)
    }

    pub(crate) fn hd_cards(&self) -> bool {
        self.layer("battlelow", 0, 6)
            .is_some_and(|img| img.width() > 12)
            || self
                .portraits
                .get(&0)
                .and_then(Option::as_ref)
                .is_some_and(|img| img.width() > 91)
            || self.hd_eyes()
    }

    /// Pixels of a battle card to each of the 77 the game gives it.
    pub(crate) fn card_scale(&self) -> u32 {
        if self.card_faces.get(&0).is_some_and(Option::is_some) {
            4
        } else if self.hd_cards() {
            2
        } else {
            1
        }
    }

    pub(crate) fn guest_key(&self, id: u16) -> u16 {
        self.guest_faces.get(&id).copied().unwrap_or(0)
    }

    pub(crate) fn layer(&self, bank: &str, group: u16, index: u16) -> Option<&Pixmap> {
        self.sprites.get(bank)?.get(&(group, index))
    }
    pub fn load(t: &Title, pack: Option<Arc<Pack>>, data: Option<&std::path::Path>) -> Self {
        let cache = data.map(|path| Assets::new(path, t.program_id()));
        let sheet_image = |t: &Title, bank: &str, name: &str, pack: Option<&Pack>| {
            cached_sheet(t, bank, name, pack, cache.as_ref(), samples(bank))
        };
        let mut a = Self {
            pack,
            models: models(t).unwrap_or_default(),
            bust: read(t, "tex/stbustup.ttd").unwrap_or_default(),
            ..Self::default()
        };
        for (slot, (bank, group)) in a.bars.iter_mut().zip(crate::ui::bars::SHEETS) {
            let raw = read(t, &format!("tex/{bank}.ttd"));
            *slot = raw.as_deref().and_then(|raw| {
                let name = sheet(raw, group)?.name;
                cached_sheet(t, bank, name, a.pack.as_deref(), None, 4)
            });
        }
        if let Some(data) = read(t, "battle/GuestParamData.tbb") {
            for (section, id) in crate::battle::GUEST_IDS.into_iter().enumerate() {
                let Some(group) = guest_face(&data, section) else {
                    continue;
                };
                a.guest_faces.insert(id, group);
                if let Some(face) = a.bust_crop(t, group) {
                    a.sprites
                        .entry("stbustup")
                        .or_default()
                        .insert((group, 1), face);
                }
            }
        }
        for (bank, groups) in [
            ("commandmenu", &[0, 1, 2][..]),
            ("battlelow", &[0, 1, 2, 3]),
            ("partypanel", &[0, 1, 2]),
            ("commonbg", &[0]),
            ("entry", &[0]),
            ("event", &[0]),
            ("mapnavi", &[3, 4]),
            ("status", &[1]),
            ("common", &[0]),
            ("messagewindow", &[0, 2]),
            ("buttonhelp", &[0]),
            ("icon", &[0, 1, 3, 7]),
            ("levelupresult", &[0, 1]),
            ("NUMBERFONT", &[1, 2]),
            ("saveload", &[0]),
            ("quest", &[0]),
            ("shop", &[0]),
            ("fusion", &[0]),
        ] {
            let Some(raw) = read(t, &format!("tex/{bank}.ttd")) else {
                continue;
            };
            let sprites = a.sprites.entry(bank).or_default();
            for &g in groups {
                let Some(meta) = sheet(&raw, g) else { continue };
                // The digits of a card's gauges are drawn large.
                let outlined = bank == "NUMBERFONT" && g == 1;
                let limit = if outlined { 4 } else { samples(bank) };
                let img = cached_sheet(t, bank, meta.name, a.pack.as_deref(), None, limit);
                let Some(img) = img else { continue };
                for (index, r) in meta.entries.chunks_exact(20).enumerate() {
                    if (bank == "entry" && !matches!(index, 23 | 41..=43))
                        || (bank == "event" && !matches!(index, 5..=8 | 17..=20 | 30 | 48))
                        || (bank == "shop"
                            && !matches!(index, 71..=73 | 90..=113 | 125 | 126 | 131..=138 | 141..=143
                                | 147 | 148 | 150 | 170 | 192 | 194 | 195 | 201..=204 | 207 | 209))
                    {
                        continue;
                    }
                    if outlined && !(36..58).contains(&index) {
                        continue;
                    }
                    if bank == "mapnavi"
                        && !matches!((g, index), (3, 1..=16 | 21..=36) | (4, 21..=25))
                    {
                        continue;
                    }
                    if bank == "status"
                        && !matches!(index, 32 | 80 | 154..=161 | 184 | 234 | 235 | 238 | 239)
                    {
                        continue;
                    }
                    if bank == "fusion"
                        && !matches!(index, 84 | 86 | 89..=91 | 101 | 102 | 143..=145 | 148 | 149 | 156 | 160 | 224..=226 | 233..=235 | 365 | 470 | 494 | 495 | 497 | 498 | 518 | 521 | 522 | 524 | 528..=530 | 533..=535 | 537 | 541..=543)
                    {
                        continue;
                    }
                    if bank == "quest"
                        && !matches!(index,5..=7|42|43|125..=127|130..=132|140|142..=147|150|151)
                    {
                        continue;
                    }
                    if let Some(mut pic) = tile(&img, r) {
                        if bank == "quest" && index == 142 {
                            clear_top(&mut pic);
                        } else if bank == "shop" && index == 148 {
                            pic = tint(pic, [239, 24, 33]);
                        } else if bank == "icon" && index == 47 {
                            // The mark on a worn piece in the lists.
                            sprites.insert((g, 0x8000 | 47), tint(pic.clone(), [255, 235, 57]));
                        } else if bank == "shop" && matches!(index, 135..=143) {
                            // Columns on an orange bar, then the NEW flag.
                            pic = tint(
                                pic,
                                match index {
                                    142 => [206, 0, 0],
                                    143 => [255, 235, 57],
                                    _ => [0; 3],
                                },
                            );
                        } else if bank == "shop" && matches!(index, 90..=134 | 192) {
                            // Titles, page tabs and columns of the equipment lists.
                            pic = tint(pic, [247, 150, 0]);
                        } else if bank == "shop" && matches!(index, 194 | 195) {
                            pic = tint(pic, [115, 223, 33]);
                        } else if bank == "shop" && index >= 201 {
                            // The appraisal's title, columns, arrow and Macca sign.
                            if index == 207 {
                                let dim = tint(pic.clone(), [113, 117, 113]);
                                sprites.insert((g, index as u16 | 0x8000), dim);
                            }
                            pic = tint(
                                pic,
                                match index {
                                    201 => [245, 148, 0],
                                    207 => [23; 3],
                                    209 => [39, 194, 212],
                                    _ => [0; 3],
                                },
                            );
                        } else if bank == "commandmenu" && g == 1 && matches!(index, 265..=271) {
                            // Titles of Equip's lists.
                            pic = tint(pic, [247, 150, 0]);
                        } else if bank == "entry" {
                            pic = tint(pic, if index == 23 { [255, 171, 0] } else { [0; 3] });
                        } else if bank == "event" {
                            let tone = match index {
                                5..=8 => [255, 217, 161],
                                17 => [171, 255, 0],
                                18 => [107, 214, 9],
                                19 => [0; 3],
                                30 => [255, 172, 0],
                                48 => [255, 239, 157],
                                _ => [255; 3],
                            };
                            pic = tint(pic, tone);
                        }
                        if bank == "messagewindow" && g == 0 {
                            match index {
                                259 | 296 | 297 => pic = tint(pic, [255, 170, 0]),
                                260 => pic = tint(pic, [0; 3]),
                                _ => (),
                            }
                        }
                        if bank == "mapnavi" && g == 3 {
                            pic = tint(
                                pic,
                                if matches!(index, 1..=8 | 21..=28) {
                                    [0, 255, 255]
                                } else {
                                    [215, 0, 255]
                                },
                            );
                        }
                        if bank == "status" && matches!(index, 32 | 80 | 154 | 184) {
                            pic = tint(pic, [255, 174, 0]);
                        }
                        if bank == "levelupresult" && g == 0 {
                            // The guest reuses the same chevron mask for unfocused rows.
                            if matches!(index, 278 | 279) {
                                sprites.insert(
                                    (g, index as u16 | 0x8000),
                                    tint(pic.clone(), [117; 3]),
                                );
                            }
                            match index {
                                92 | 208 => pic = tint(pic, [255, 166, 0]),
                                133 | 143 | 144 | 158..=162 | 198 => pic = tint(pic, [0; 3]),
                                99 | 163 | 170..=174 | 278 | 279 => pic = tint(pic, [165, 255, 53]),
                                164 => pic = tint(pic, [95; 3]),
                                _ => (),
                            }
                        }
                        if bank == "saveload" {
                            match index {
                                23 => tint_vertical(&mut pic, [255, 255, 128], [56, 200, 10]),
                                34 | 41 => pic = tint(pic, [27, 26, 25]),
                                48..=51 => pic = tint(pic, [75; 3]),
                                52 => pic = tint(pic, [218, 62, 91]),
                                54 => pic = tint(pic, [39, 194, 212]),
                                55 => pic = tint(pic, [244, 152, 0]),
                                110 => pic = tint(pic, [114, 224, 39]),
                                33 | 93 | 94 => pic = tint(pic, [255, 167, 0]),
                                40 => pic = tint(pic, [174, 173, 174]),
                                _ => (),
                            }
                        }
                        if bank == "partypanel" && g == 0 {
                            match index {
                                4 => {
                                    let parts = gauge_parts(&pic).into_iter().zip(GAUGES..);
                                    sprites.extend(parts.filter_map(|(p, i)| Some(((g, i), p?))));
                                }
                                32 => {
                                    let dark = tint(pic.clone(), [0; 3]);
                                    sprites.insert((g, DARK_PARTY), dark);
                                }
                                _ => (),
                            }
                        }
                        if outlined {
                            let red = tint(pic.clone(), [255, 57, 49]);
                            sprites.insert((g, index as u16 + 100), red);
                        }
                        if bank == "NUMBERFONT" && g == 2 {
                            // The four digit sets use independent vertex gradients.
                            let tones = match index {
                                20..=29 => Some(([252, 79, 70], [220, 15, 20])),
                                30..=39 => Some(([255; 3], [251, 235, 57])),
                                40..=49 => Some(([208, 211, 235], [87, 47, 222])),
                                50..=59 => Some(([255; 3], [114, 224, 39])),
                                _ => None,
                            };
                            if let Some((top, bottom)) = tones {
                                tint_vertical(&mut pic, top, bottom);
                            }
                        }
                        if bank == "battlelow" && g == 1 {
                            // IV colors these white masks at draw time. Block stays white.
                            match index {
                                0 => pic = tint(pic, [252, 79, 70]),
                                2 => pic = tint(pic, [220, 15, 20]),
                                1 | 4 => pic = tint(pic, [251, 235, 57]),
                                3 | 56 => pic = tint(pic, [118, 88, 219]),
                                5 | 57 => pic = tint(pic, [114, 224, 39]),
                                6 => {
                                    let stride = pic.width() as usize * 4;
                                    let denom = (2 * pic.height()) as usize;
                                    for (y, row) in
                                        pic.data_mut().chunks_exact_mut(stride).enumerate()
                                    {
                                        let shade =
                                            255 - ((2 * y + 1) * 255 / denom).min(255) as u16;
                                        for px in row.chunks_exact_mut(4) {
                                            for c in &mut px[1..3] {
                                                *c = ((u16::from(*c) * shade + 127) / 255) as u8;
                                            }
                                        }
                                    }
                                }
                                7 => pic = tint(pic, [255, 235, 57]),
                                9 => pic = tint(pic, [123, 207, 247]),
                                _ => (),
                            }
                        }
                        if bank == "quest" {
                            // Cells 5–7 share a mask. The guest fills half a
                            // star for odd difficulty values.
                            let half = (index == 7).then(|| tint(pic.clone(), [255, 212, 0]));
                            pic = tint(
                                pic,
                                match index {
                                    5 => [255, 212, 0],
                                    6 | 7 => [126, 125, 128],
                                    42 => [66, 148, 23],
                                    43 => [216, 136, 24],
                                    125..=127 | 142 | 143 => [0, 0, 0],
                                    130..=132 => [255, 169, 0],
                                    150 => [255, 249, 71],
                                    151 => [219, 0, 0],
                                    _ => [255; 3],
                                },
                            );
                            if let Some(full) = half {
                                let w = pic.width() as usize;
                                for (row, gold) in pic
                                    .pixels_mut()
                                    .chunks_exact_mut(w)
                                    .zip(full.pixels().chunks_exact(w))
                                {
                                    row[..w / 2].copy_from_slice(&gold[..w / 2]);
                                }
                            }
                        }
                        if bank == "fusion" {
                            pic = match index {
                                518 | 524 | 541 | 542 => tint(pic, [255, 171, 0]),
                                494 | 495 => tint(pic, [128; 3]),
                                497 | 498 | 543 => tint(pic, [237, 14, 20]),
                                522 => tint(pic, [0; 3]),
                                528..=530 => tint(pic, [35, 35, 35]),
                                537 => tint(pic, [151, 232, 0]),
                                _ => pic,
                            };
                        }
                        sprites.insert((g, index as u16), pic);
                    }
                }
            }
        }
        // IV modulates these white glyphs at draw time. Their tint is
        // fixed per map marker, so apply it once to premultiplied texels.
        if let Some(icons) = a.sprites.get_mut("icon") {
            for (id, rgb) in [
                (1, 0x218ed6u32),
                (2, 0x218ed6),
                (41, 0x218ed6),
                (42, 0x218ed6),
                (12, 0x008252),
                (52, 0x008252),
            ] {
                if let Some(sprite) = icons.get_mut(&(7, id)) {
                    for pixel in sprite.data_mut().chunks_exact_mut(4) {
                        for (c, tint) in pixel.iter_mut().zip(&rgb.to_be_bytes()[1..]) {
                            *c = ((*c as u16 * *tint as u16 + 127) / 255) as u8;
                        }
                    }
                }
            }
        }
        // Native textures contain grayscale masks. Apply IV's vertex colors
        // once, before caching the command glyphs and their two button faces.
        for (bank, index, color) in [
            ("battlelow", 6, [255, 235, 57]),
            ("battlelow", 7, [107, 186, 41]),
            ("battlelow", 221, [74, 74, 74]),
            ("battlelow", 222, [114, 224, 39]),
            ("battlelow", 291, [239, 97, 0]),
            ("commandmenu", 34, [74, 74, 74]),
            ("commandmenu", 35, [114, 224, 39]),
        ] {
            if let Some(image) = a.sprites.get_mut(bank).and_then(|b| b.get_mut(&(0, index))) {
                if index == 34 || index == 221 {
                    let stride = image.width() as usize * 4;
                    let end = image.height().saturating_sub(1).max(1) as u16;
                    for (y, row) in image.data_mut().chunks_exact_mut(stride).enumerate() {
                        let tone = 28 + 55 * y as u16 / end;
                        for p in row.chunks_exact_mut(4) {
                            for c in &mut p[..3] {
                                *c = (*c as u16 * tone / 255) as u8;
                            }
                        }
                    }
                } else {
                    *image = tint(image.clone(), color);
                }
            }
        }
        // The words under the chosen battle command are its own green.
        if let Some(bank) = a.sprites.get_mut("battlelow") {
            for index in 231..=238 {
                if let Some(word) = bank.get_mut(&(0, index)) {
                    *word = tint(word.clone(), [114, 224, 39]);
                }
            }
        }
        for (label, id) in [
            ("Skill", 36),
            ("Item", 38),
            ("Stock", 42),
            ("Equip", 46),
            ("Sword", 47),
            ("Gun", 48),
            ("Bullet", 49),
            ("Head", 50),
            ("Upper Body", 51),
            ("Lower Body", 52),
            ("Accessory", 53),
            ("Status", 54),
            ("Party", 55),
            ("Analyze", 56),
            ("Quest", 59),
            ("Main", 59),
            ("Challenge", 62),
            ("Mido", 65),
            ("Book", 68),
            ("View", 68),
            ("Register", 69),
            ("Search", 66),
            ("Special", 67),
            ("Fusion", 208),
            ("Talk", 78),
            ("Burroughs", 72),
            ("Save", 73),
            ("Load", 74),
            ("App", 57),
            ("StreetPass", 253),
            ("Difficulty", 241),
            ("Play Log", 77),
            ("Expendable", 39),
            ("Relic", 40),
            ("Valuable", 41),
            ("Summon", 43),
            ("Delete", 45),
        ] {
            a.icon(label, false, "commandmenu", id);
        }
        for (label, id) in [
            ("Skill", 239),
            ("DDS", 240),
            ("Item", 241),
            ("Talk", 242),
            ("Swap", 243),
            ("Flee", 244),
            ("Next", 245),
            ("Fusion", 246),
        ] {
            a.icon(label, true, "battlelow", id);
        }
        // So are the words under the chosen Camp command. Labels share some.
        let words: std::collections::HashSet<u16> = a
            .captions
            .iter()
            .filter(|((_, battle), _)| !battle)
            .map(|(_, pair)| pair[1])
            .collect();
        if let Some(bank) = a.sprites.get_mut("commandmenu") {
            for index in words {
                if let Some(word) = bank.get_mut(&(0, index)) {
                    *word = tint(word.clone(), [114, 224, 39]);
                }
            }
        }
        // The 32x16 strips are a separate painting, not a crop of the bust.
        a.eyes.push(
            sheet_image(t, "faceiconall", "icon_pc001", a.pack.as_deref()).map(|img| img.pixels),
        );
        for (name, n) in [("faceiconall", 512), ("faceiconall_002", 128)] {
            let sheet = sheet_image(t, "faceiconall", name, a.pack.as_deref());
            for i in 0..n {
                a.eyes.push(
                    sheet
                        .as_ref()
                        .and_then(|s| s.crop(i % 16 * 32, i / 16 * 16, 32, 16)),
                );
            }
        }
        a.prepare(t, 0);
        a.prepare_card(t, 0);
        a
    }
    fn icon(&mut self, label: &'static str, battle: bool, bank: &str, id: u16) {
        // Battle and Camp have separate banks of outlined USA captions.
        // A handful of localized command labels share an icon, not a name.
        let pair = match (battle, label) {
            (true, _) => [id - 16, id - 8],
            (false, "Fusion") => [210, 211],
            (false, "View") => [214, 215],
            (false, "Main") => [145, 188],
            (false, "Quest") => [144, 187],
            (false, "Challenge") => [148, 191],
            (false, "StreetPass") => [255, 256],
            (false, "Difficulty") => [243, 244],
            _ => [id + 86, id + 129],
        };
        self.captions.insert((label, battle), pair);
        self.command_icon(label, battle, bank, id);
    }
    pub fn caption(
        &self,
        dst: &mut impl Surface,
        label: &str,
        battle: bool,
        rect: Box2,
        active: bool,
    ) -> bool {
        self.captions.get(&(label, battle)).is_some_and(|pair| {
            self.sprite(
                dst,
                if battle { "battlelow" } else { "commandmenu" },
                0,
                pair[active as usize],
                rect,
                1.,
            )
        })
    }
    fn command_icon(&mut self, label: &'static str, battle: bool, bank: &str, id: u16) {
        if let Some(img) = self.sprites.get(bank).and_then(|b| b.get(&(0, id))) {
            self.commands.insert(
                (label, battle),
                [img.clone(), tint(img.clone(), [13, 19, 12])],
            );
        }
    }
    fn bust_crop(&self, t: &Title, group: u16) -> Option<Pixmap> {
        self.bust_at(t, group, samples("stbustup"))
    }
    fn bust_at(&self, t: &Title, group: u16, limit: u32) -> Option<Pixmap> {
        let s = sheet(&self.bust, group)?;
        let image = cached_sheet(t, "stbustup", s.name, self.pack.as_deref(), None, limit)?;
        tile(&image, s.entries.get(20..)?)
    }
    pub fn prepare(&mut self, t: &Title, species: u16) {
        if self.portraits.contains_key(&species) {
            return;
        }
        let pic = self
            .models
            .get(&species)
            .and_then(|&group| self.bust_crop(t, group));
        self.portraits.insert(species, pic);
    }
    /// Also have a battle card's own portrait ready, if the pack has a finer one.
    pub fn prepare_card(&mut self, t: &Title, species: u16) {
        if self.pack.is_none() || self.card_faces.contains_key(&species) {
            return;
        }
        let usual = self.portraits.get(&species).and_then(Option::as_ref);
        let usual = usual.map_or(0, Pixmap::width);
        let pic = self
            .models
            .get(&species)
            .and_then(|&group| self.bust_at(t, group, 4))
            .filter(|pic| pic.width() > usual);
        self.card_faces.insert(species, pic);
    }
    pub fn has(&self, species: u16) -> bool {
        self.portraits.contains_key(&species)
    }
    /// Save previews and party rows use species IDs. Slot 0 is Flynn.
    pub fn eye(&self, dst: &mut impl Surface, species: u16, rect: Box2, opacity: f32) -> bool {
        self.models
            .get(&species)
            .is_some_and(|&key| self.eye_key(dst, key, rect, opacity))
    }
    /// A face atlas cell corresponds to its model, so use model + 1 here.
    pub fn eye_key(&self, dst: &mut impl Surface, key: u16, rect: Box2, opacity: f32) -> bool {
        self.eyes
            .get(key as usize)
            .and_then(Option::as_ref)
            .is_some_and(|p| blit(dst, p, rect, opacity))
    }
    /// Fill the narrow fusion card, keeping the original bust proportions.
    pub fn fusion_portrait(
        &mut self,
        dst: &mut impl Surface,
        id: u16,
        b: Box2,
        opacity: f32,
        hidden: bool,
    ) {
        let Some(Some(pic)) = self.portraits.get(&id) else {
            return;
        };
        // A special fusion can reveal the outline without revealing either
        // the portrait or its name. Preserve the normal cached bust for later.
        let pic: &Pixmap = if hidden {
            self.afflicted
                .entry((id, [0; 3]))
                .or_insert_with(|| tint(pic.clone(), [0; 3]))
        } else {
            pic
        };
        let (dst, grid) = dst.parts();
        let b @ [x, y, w, h] = grid.place(b);
        let scale = (w as f32 / pic.width() as f32).max(h as f32 / pic.height() as f32);
        let left = x as f32 + (w as f32 - scale * pic.width() as f32) * 0.5;
        let transform = Transform::from_row(scale, 0., 0., scale, left, y as f32);
        if !scaled(dst, pic, transform, opacity, b) {
            blit(dst, pic, b, opacity);
        }
    }
    pub fn battle_portrait(
        &mut self,
        dst: &mut Pixmap,
        species: u16,
        rect: Box2,
        tone: Option<[u8; 3]>,
    ) {
        let fine = self.card_faces.get(&species).and_then(Option::as_ref);
        let usual = self.portraits.get(&species).and_then(Option::as_ref);
        let Some(face) = fine.or(usual) else {
            return;
        };
        // Only the bust is tinted. Preserve alpha and the original art for
        // the next healthy card or an open fusion comparison.
        let pic: &Pixmap = if let Some(tone) = tone {
            self.afflicted
                .entry((species, tone))
                .or_insert_with(|| tint(face.clone(), tone))
        } else {
            face
        };
        let [x, y, w, h] = rect;
        if (pic.width() as i32, pic.height() as i32) == (w, h) {
            lay(dst, pic, [x, y], h);
        } else {
            blit(dst, pic, rect, 1.);
        }
    }
    pub fn command(
        &self,
        dst: &mut impl Surface,
        label: &str,
        battle: bool,
        rect: Box2,
        active: bool,
    ) -> bool {
        self.commands.get(&(label, battle)).is_some_and(|pics| {
            let paint = if battle { blit_small } else { blit };
            paint(dst, &pics[active as usize], rect, 1.)
        })
    }
    pub(crate) fn map_glyph(&self, id: u16) -> Option<&Pixmap> {
        let bank = match id / 1000 {
            3 => "mapnavi",
            7 => "icon",
            _ => return None,
        };
        self.sprites.get(bank)?.get(&(id / 1000, id % 1000))
    }
    /// A sprite brightened `light` 256ths past its own colors, as far as white.
    pub fn lit_sprite(
        &self,
        dst: &mut impl Surface,
        bank: &str,
        index: u16,
        rect: Box2,
        light: u16,
    ) -> bool {
        let Some(image) = self.sprites.get(bank).and_then(|b| b.get(&(0, index))) else {
            return false;
        };
        let mut image = image.clone();
        for px in image.data_mut().chunks_exact_mut(4) {
            let alpha = u32::from(px[3]);
            for c in &mut px[..3] {
                *c = (u32::from(*c) * (256 + u32::from(light)) / 256).min(alpha) as u8;
            }
        }
        if bank == "battlelow" {
            return blit_small(dst, &image, rect, 1.);
        }
        blit(dst, &image, rect, 1.)
    }
    pub fn sprite(
        &self,
        dst: &mut impl Surface,
        bank: &str,
        group: u16,
        index: u16,
        rect: Box2,
        opacity: f32,
    ) -> bool {
        let paint = match bank {
            "battlelow" | "NUMBERFONT" => blit_small,
            _ => blit,
        };
        self.sprites
            .get(bank)
            .and_then(|b| b.get(&(group, index)))
            .is_some_and(|p| paint(dst, p, rect, opacity))
    }
}
#[cfg(test)]
mod scaled_tests {
    use super::*;

    #[test]
    fn a_status_word_loses_only_the_sliver_above_it() {
        for (height, gone) in [(14, 0), (28, 1), (56, 2)] {
            let mut word = Pixmap::new(8, height).unwrap();
            word.fill(tiny_skia::Color::WHITE);
            clear_top(&mut word);
            for y in 0..height {
                let alpha = word.pixel(3, y).unwrap().alpha();
                assert_eq!(alpha, if y < gone { 0 } else { 255 });
            }
        }
    }

    #[test]
    fn a_cards_gauges_come_apart_without_a_seam() {
        for scale in [1, 2, 4] {
            let sheet = Pixmap::new(45 * scale, 19 * scale).unwrap();
            let parts = gauge_parts(&sheet).map(Option::unwrap);
            for row in parts.chunks_exact(3) {
                assert_eq!(row.iter().map(|p| p.width()).sum::<u32>(), 45 * scale);
            }
            assert_eq!(parts[0].height() + parts[3].height(), 19 * scale);
        }
    }
    #[test]
    fn atlas_crop_scales_coordinates_before_applying_flip_flags() {
        let mut pixels = Pixmap::new(8, 8).unwrap();
        for (i, p) in pixels.data_mut().chunks_exact_mut(4).enumerate() {
            p.copy_from_slice(&[i as u8, 0, 0, 255]);
        }
        let sheet = SheetImage { pixels, scale: 2 };
        let tag = [1, 0, 1, 0, 2, 128, 1, 128];
        let cell = tile(&sheet, &tag).unwrap();
        assert_eq!((cell.width(), cell.height()), (4, 2));
        assert_eq!(
            cell.data()
                .chunks_exact(4)
                .map(|p| p[0])
                .collect::<Vec<_>>(),
            [29, 28, 27, 26, 21, 20, 19, 18]
        );
        assert!(tile(&sheet, &[3, 0, 1, 0, 2, 128, 1, 128]).is_none());
    }

    #[test]
    fn a_card_takes_the_finer_portrait_and_other_pages_the_usual_one() {
        let filled = |w, h, [r, g, b]: [u8; 3]| {
            let mut p = Pixmap::new(w, h).unwrap();
            p.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
            p
        };
        let mut atlas = Atlas::default();
        atlas.portraits.insert(0, Some(filled(2, 2, [255, 0, 0])));
        assert_eq!(atlas.card_scale(), 1);
        let mut out = Pixmap::new(4, 4).unwrap();
        atlas.battle_portrait(&mut out, 0, [0, 0, 4, 4], None);
        assert_eq!(&out.data()[..4], &[255, 0, 0, 255]);
        atlas.card_faces.insert(0, Some(filled(4, 4, [0, 255, 0])));
        assert_eq!(atlas.card_scale(), 4);
        atlas.battle_portrait(&mut out, 0, [0, 0, 4, 4], None);
        assert_eq!(&out.data()[..4], &[0, 255, 0, 255]);
        atlas.fusion_portrait(&mut out, 0, [0, 0, 4, 4], 1., false);
        assert_eq!(&out.data()[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn a_portrait_at_its_own_size_is_cut_at_the_cards_edges() {
        let mut face = Pixmap::new(3, 3).unwrap();
        for (i, px) in face.data_mut().chunks_exact_mut(4).enumerate() {
            px.copy_from_slice(&[[0; 4], [60, 30, 0, 128], [i as u8, 9, 9, 255]][i % 3]);
        }
        for (x, y) in [(0, 0), (-1, -2), (2, 1), (-3, 0), (0, 4), (9, 9)] {
            let mut now = Pixmap::new(4, 4).unwrap();
            now.fill(tiny_skia::Color::from_rgba8(100, 100, 100, 255));
            let mut before = now.clone();
            lay(&mut now, &face, [x, y], face.height() as i32);
            blit(&mut before, &face, [x, y, 3, 3], 1.);
            let pairs = now.data().iter().zip(before.data());
            assert!(
                pairs.map(|(a, b)| a.abs_diff(*b)).max() <= Some(1),
                "{x} {y}"
            );
        }
    }

    #[test]
    fn half_size_averages_each_square_of_four() {
        let mut src = Pixmap::new(4, 2).unwrap();
        for (i, px) in src.data_mut().chunks_exact_mut(4).enumerate() {
            px.copy_from_slice(&[10 * i as u8, 0, 0, 255]);
        }
        let half = halved(&src).unwrap();
        assert_eq!((half.width(), half.height()), (2, 1));
        assert_eq!(half.data(), &[25, 0, 0, 255, 45, 0, 0, 255]);
    }

    #[test]
    fn poison_tint_leaves_the_healthy_bust_in_the_cache() {
        let mut atlas = Atlas::default();
        let mut face = Pixmap::new(2, 1).unwrap();
        face.data_mut()[..4].fill(255);
        atlas.portraits.insert(9, Some(face));
        for tone in [
            Some([183, 83, 211]),
            Some([128, 100, 14]),
            None,
            Some([183, 83, 211]),
        ] {
            let mut out = Pixmap::new(2, 1).unwrap();
            atlas.battle_portrait(&mut out, 9, [0, 0, 2, 1], tone);
            let [r, g, b] = tone.unwrap_or([255; 3]);
            let color = [r, g, b, 255];
            assert_eq!(&out.data()[..4], &color);
            assert_eq!(&out.data()[4..], &[0; 4]);
        }
    }

    #[test]
    fn matches_skia_on_position_alpha_and_clipped_edges() {
        let mut random = 83u32;
        let mut next = || {
            random = random.wrapping_mul(1664525).wrapping_add(1013904223);
            (random >> 24) as u8
        };
        let mut image = |w, h| {
            let mut p = Pixmap::new(w, h).unwrap();
            for v in p.data_mut() {
                *v = next();
            }
            premultiply(p.data_mut().as_chunks_mut::<4>().0);
            p
        };
        for (sw, sh, w, h) in [
            (91, 145, 59, 94),
            (91, 145, 41, 64),
            (24, 24, 42, 42),
            (52, 18, 56, 36),
            (34, 34, 66, 66),
            (46, 46, 82, 82),
            (24, 24, 62, 62),
            (64, 64, 112, 112),
            (2, 2, 183, 9),
            (89, 51, 293, 118),
            (12, 12, 29, 29),
            (3, 5, 4, 1),
            (400, 3, 100, 3),
        ] {
            let src = image(sw, sh);
            for (x, y) in [
                (0, 0),
                (17, 31),
                (-9, 7),
                (299, 132),
                (12, -10),
                (183, 61),
                (1247, 679),
                (408, 209),
            ] {
                for alpha in [1., 0.57, 0.42, 0.8, 0.001, 0., 0.93] {
                    let mut dst = image(
                        if x > 300 { 1280 } else { 320 },
                        if y > 140 { 720 } else { 160 },
                    );
                    let mut base = dst.clone();
                    let tr = Transform::from_row(
                        w as f32 / sw as f32,
                        0.,
                        0.,
                        h as f32 / sh as f32,
                        x as f32,
                        y as f32,
                    );
                    base.draw_pixmap(
                        0,
                        0,
                        src.as_ref(),
                        &PixmapPaint {
                            opacity: alpha,
                            quality: FilterQuality::Bilinear,
                            ..Default::default()
                        },
                        tr,
                        None,
                    );
                    blit(&mut dst, &src, [x, y, w, h], alpha);
                    assert!(
                        base.data() == dst.data(),
                        "src={sw}x{sh} dst={x},{y} {w}x{h} alpha={alpha} n={}",
                        base.data()
                            .iter()
                            .zip(dst.data())
                            .filter(|(a, b)| a != b)
                            .count()
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod guest_tests {
    use super::*;
    #[test]
    fn guest_model_is_in_the_trailer_not_the_nominal_stat_stride() {
        let mut buf = [0u8; 124];
        buf[0..4].copy_from_slice(b"TBCR");
        buf[4] = 16;
        buf[8] = 1;
        buf[16..20].copy_from_slice(b"TBL1");
        buf[20] = 92;
        buf[24] = 84;
        buf[122..].copy_from_slice(&459u16.to_le_bytes());
        assert_eq!(guest_face(&buf, 0), Some(460));
        assert_eq!(guest_face(&buf, 1), None);
        assert_eq!(guest_face(&buf[..123], 0), None);
        buf[20] = 84;
        assert_eq!(guest_face(&buf, 0), None);
    }
}
