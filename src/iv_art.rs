//! IV USA artwork, read from the current title. No framebuffer dependency.
//! STEX and LZ11 decoding adapted from Dagda ui/assets.rs and map.rs.
use std::collections::HashMap;
use tiny_skia::{FilterQuality, IntRect, Pixmap, PixmapPaint, Transform};
use zakuro_fs::Title;
use zakuro_gpu::texture::TextureFormat;

fn word(d: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(d[i..i + 4].try_into().unwrap())
}
fn half(d: &[u8], i: usize) -> u16 {
    u16::from_le_bytes(d[i..i + 2].try_into().unwrap())
}
pub fn decompress(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 4 || bytes[0] != 17 {
        return None;
    }
    let mut n = (word(bytes, 0) >> 8) as usize;
    let mut stream = bytes[4..].iter().copied().map(usize::from);
    if n == 0 {
        n = word(bytes.get(4..8)?, 0) as usize;
        stream.nth(3)?;
    }
    if n > 32 * 1024 * 1024 {
        return None;
    }
    let mut data = Vec::with_capacity(n);
    while data.len() < n {
        let flags = stream.next()?;
        for k in 0..8 {
            if data.len() >= n {
                break;
            }
            let b = stream.next()?;
            if flags & (128 >> k) == 0 {
                data.push(b as u8);
                continue;
            }
            let (len, tail) = match b >> 4 {
                0 => {
                    let b = (b << 8) + stream.next()?;
                    ((b >> 4) + 17, b & 15)
                }
                1 => {
                    let b = ((b & 15) << 16) + (stream.next()? << 8) + stream.next()?;
                    ((b >> 4) + 273, b & 15)
                }
                len => (len + 1, b & 15),
            };
            let distance = (tail << 8) + stream.next()? + 1;
            if distance > data.len() || len > n - data.len() {
                return None;
            }
            for _ in 0..len {
                data.push(data[data.len() - distance])
            }
        }
    }
    Some(data)
}
pub(crate) fn read(title: &Title, path: &str) -> Option<Vec<u8>> {
    if let Some((_, replacement)) = title
        .layered
        .as_ref()
        .and_then(|l| l.modded_files(|p| p.eq_ignore_ascii_case(path)).pop())
    {
        return Some(replacement.to_vec());
    }
    let file = title.romfs.as_ref()?.lookup(path).ok()?;
    if file.data_size > 16 << 20 {
        return None;
    }
    Some(
        title
            .read_romfs(&file, 0, file.data_size as usize)?
            .to_vec(),
    )
}
pub(crate) fn stex(d: &[u8]) -> Option<Pixmap> {
    if d.first() == Some(&17) {
        let raw = decompress(d)?;
        return decode(&raw);
    }
    decode(d)
}
pub(crate) fn texture(d: &[u8]) -> Option<(TextureFormat, u32, u32, &[u8])> {
    if d.len() < 128 || &d[..4] != b"STEX" {
        return None;
    }
    let (w, h) = (word(d, 12), word(d, 16));
    if !(8..=4096).contains(&w) || !(8..=4096).contains(&h) || w % 8 != 0 || h % 8 != 0 {
        return None;
    }
    let fmt = match (word(d, 20), word(d, 24)) {
        (0x8034, _) => TextureFormat::Rgba5551,
        (0x8033, _) => TextureFormat::Rgba4,
        (0x8363, _) => TextureFormat::Rgb565,
        (0x1401, 0x6752) => TextureFormat::Rgba8,
        (0x1401, 0x6758) => TextureFormat::La8,
        (0x1401, 0x675b) => TextureFormat::Etc1A4,
        (0x1401, 0x675a) => TextureFormat::Etc1,
        (0x1401, 0x6757) => TextureFormat::A8,
        _ => return None,
    };
    let pixels = d.get(word(d, 32) as usize..)?;
    let len = (w * h * fmt.bits_per_pixel() / 8) as usize;
    Some((fmt, w, h, pixels.get(..len)?))
}

fn decode(d: &[u8]) -> Option<Pixmap> {
    let (fmt, w, h, pixels) = texture(d)?;
    let mut out = Pixmap::new(w, h)?;
    let rgba = out.data_mut().as_chunks_mut::<4>().0;
    if !zakuro_gpu::raster::decode_texture(fmt, w, h, pixels, rgba) {
        return None;
    }
    premultiply(rgba);
    Some(out)
}
fn premultiply(rgba: &mut [[u8; 4]]) {
    // Keep the original straight-to-premultiplied rounding, including
    // transparent sprite edges. Pixels are valid before handing back to skia.
    for [r, g, b, a] in rgba {
        let mul = |v: u8| ((v as u16 * u16::from(*a) + 127) / 255) as u8;
        *r = mul(*r);
        *g = mul(*g);
        *b = mul(*b);
    }
}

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
fn image(t: &Title, bank: &str, name: &str) -> Option<Pixmap> {
    for ext in ["stex", "cmp"] {
        if let Some(d) = read(t, &format!("tex/stex/{bank}/{name}.{ext}")) {
            return stex(&d);
        }
    }
    None
}

type Box2 = [i32; 4];
fn tile(p: &Pixmap, r: &[u8]) -> Option<Pixmap> {
    r.get(..8)?;
    let [x, y, w, h] = [0, 2, 4, 6].map(|i| half(r, i));
    let (width, height) = ((w & 0x7fff) as u32, (h & 0x7fff) as u32);
    if u32::from(x) + width > p.width() || u32::from(y) + height > p.height() {
        return None;
    }
    let mut out = p.clone_rect(IntRect::from_xywh(x as i32, y as i32, width, height)?)?;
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
fn tint(mut img: Pixmap, tone: [u8; 3]) -> Pixmap {
    for px in img.data_mut().chunks_exact_mut(4) {
        for (c, k) in px[..3].iter_mut().zip(tone) {
            *c = ((u16::from(*c) * u16::from(k) + 127) / 255) as u8;
        }
    }
    img
}
fn blit(dst: &mut Pixmap, src: &Pixmap, [x, y, w, h]: Box2, opacity: f32) -> bool {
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
#[derive(Default)]
pub struct Atlas {
    sprites: HashMap<&'static str, HashMap<(u16, u16), Pixmap>>,
    commands: HashMap<(&'static str, bool), [Pixmap; 2]>,
    bust: Vec<u8>,
    models: HashMap<u16, u16>,
    portraits: HashMap<u16, Option<Pixmap>>,
}
impl Atlas {
    pub fn load(t: &Title) -> Self {
        let mut a = Self {
            models: models(t).unwrap_or_default(),
            bust: read(t, "tex/stbustup.ttd").unwrap_or_default(),
            ..Self::default()
        };
        for (bank, groups) in [
            ("commandmenu", &[0, 1, 2][..]),
            ("battlelow", &[0, 1, 3]),
            ("partypanel", &[0, 1, 2]),
            ("messagewindow", &[0, 2]),
            ("buttonhelp", &[0]),
            ("icon", &[0, 1, 3, 7]),
            ("levelupresult", &[0]),
            ("NUMBERFONT", &[2]),
            ("saveload", &[0]),
        ] {
            let Some(raw) = read(t, &format!("tex/{bank}.ttd")) else {
                continue;
            };
            let sprites = a.sprites.entry(bank).or_default();
            for &g in groups {
                let Some(meta) = sheet(&raw, g) else { continue };
                let Some(img) = image(t, bank, meta.name) else {
                    continue;
                };
                for (index, r) in meta.entries.chunks_exact(20).enumerate() {
                    if let Some(pic) = tile(&img, r) {
                        sprites.insert((g, index as u16), pic);
                    }
                }
            }
        }
        for (label, id) in [
            ("Skill", 36),
            ("Item", 38),
            ("Stock", 42),
            ("Equip", 46),
            ("Status", 54),
            ("Quest", 59),
            ("Burroughs", 72),
            ("Save", 73),
            ("Load", 74),
            ("App", 57),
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
            ("Item", 241),
            ("Talk", 242),
            ("Swap", 243),
            ("Flee", 244),
            ("Next", 245),
            ("Fusion", 246),
        ] {
            a.icon(label, true, "battlelow", id);
        }
        a.prepare(t, 0);
        a
    }
    fn icon(&mut self, label: &'static str, battle: bool, bank: &str, id: u16) {
        if let Some(img) = self.sprites.get(bank).and_then(|b| b.get(&(0, id))) {
            self.commands.insert(
                (label, battle),
                [img.clone(), tint(img.clone(), [13, 19, 12])],
            );
        }
    }
    pub fn prepare(&mut self, t: &Title, species: u16) {
        if self.portraits.contains_key(&species) {
            return;
        }
        let pic = (|| {
            let group = *self.models.get(&species)?;
            let s = sheet(&self.bust, group)?;
            let image = image(t, "stbustup", s.name)?;
            tile(&image, s.entries.get(20..)?)
        })();
        self.portraits.insert(species, pic);
    }
    pub fn portrait(&self, dst: &mut Pixmap, species: u16, rect: Box2, opacity: f32) -> bool {
        self.portraits
            .get(&species)
            .and_then(Option::as_ref)
            .is_some_and(|p| blit(dst, p, rect, opacity))
    }
    pub fn command(
        &self,
        dst: &mut Pixmap,
        label: &str,
        battle: bool,
        rect: Box2,
        active: bool,
    ) -> bool {
        self.commands
            .get(&(label, battle))
            .is_some_and(|pics| blit(dst, &pics[active as usize], rect, 1.))
    }
    pub fn sprite(
        &self,
        dst: &mut Pixmap,
        bank: &str,
        group: u16,
        index: u16,
        rect: Box2,
        opacity: f32,
    ) -> bool {
        self.sprites
            .get(bank)
            .and_then(|b| b.get(&(group, index)))
            .is_some_and(|p| blit(dst, p, rect, opacity))
    }
}
