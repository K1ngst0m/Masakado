//! Field HUD. Use the displayed atlas, rooms and visibility cells together.
//! The destination can change several ticks before a new floor is ready.
use crate::game::{ptr, string};
use crate::iv_art::{sheet_image, SheetImage};
use crate::pages::{area_section, byte, half, table};
use std::collections::BTreeSet;
use tiny_skia::Pixmap;
use zakuro_core::memory::Memory;
use zakuro_fs::Title;

#[derive(Debug, PartialEq, Clone)]
struct Tile {
    // Room origins are in full-sized map space even at half zoom.
    // Connectors are individual markers with no discovery grid.
    origin: Option<(u8, i32, i32)>,
    display: [i32; 2],
    tint: [u8; 4],
    uv: [u16; 4],
}
#[derive(Debug, PartialEq, Clone)]
pub struct Chart {
    pub atlas: u32,
    pub title: String,
    pub failed: bool,
    pub viewed: Option<String>,
    pub category: u8,
    pub player: Option<[i32; 2]>,
    pub floor: i8,
    pub buttons: [bool; 4],
    pub pressed: [u8; 4],
    pub zoomed_out: bool,
    pub open: bool,
    pub heading: i32,
    tiles: Vec<Tile>,
    pub markers: Vec<(u16, [i32; 4], [u8; 4])>,
    cells: BTreeSet<(u8, i32, i32)>,
}
const NARAKU: u32 = 10;
/// How much of the fog the stone around the hole has taken on.
const PASSAGE_FOG: f32 = 0.52;
/// Naraku's stairs between the strata are open at the back of the model. The
/// game clears to black, so the hole shows as a black square. Clear to the
/// passage's fog there, and keep doing so while someone talks.
pub fn fog_backdrop(view: &crate::game::View, share: f32) -> f32 {
    use crate::game::View;
    match view {
        View::Field(c, _) if c.atlas == NARAKU => PASSAGE_FOG,
        View::Hidden | View::Actions(_) | View::Choice { .. } => share,
        _ => 0.,
    }
}
fn number(m: &Memory, at: u32) -> Option<i32> {
    let n = f32::from_bits(m.plain_read32(at)?);
    (n.is_finite() && n.abs() < 32768.).then(|| n.round() as i32)
}
// Automap sprite groups are not map numbers. Naraku uses group 9
// (am010), Kiccigiorgi Forest group 10 (am013). Follow the relocated
// TTD directory and verify the active sheet during area changes.
fn map_sheet(name: [u8; 6], atlas: u32) -> bool {
    matches!(&name[..2], b"am")
        && name[5] == 0
        && name[2..5].iter().all(u8::is_ascii_digit)
        && name[2..5]
            .iter()
            .fold(0u32, |v, c| v * 10 + u32::from(c - b'0'))
            == atlas
}
fn crop(m: &Memory, atlas: u32, sprite: u16) -> Option<[u16; 4]> {
    let root = ptr(m, 0x44ea28)?;
    let archive = ptr(m, root + 51 * 24)?;
    let header = ptr(m, archive + 4)?;
    let group = u32::from(sprite / 1000);
    let index = sprite % 1000;
    if group >= m.plain_read32(header + 40)? {
        return None;
    }
    let array = ptr(m, ptr(m, archive)? + group * 32 + 4)?;
    if index >= u16::from(byte(m, array + 12)?) {
        return None;
    }
    let name = m.plain_read32(array + 8)?;
    let mut bytes = [0; 6];
    for (i, c) in bytes.iter_mut().enumerate() {
        *c = byte(m, name.checked_add(i as u32)?)?;
    }
    if !map_sheet(bytes, atlas) {
        return None;
    }
    let uv = ptr(m, array)? + u32::from(index) * 20;
    Some([
        half(m, uv)?,
        half(m, uv + 2)?,
        half(m, uv + 4)?,
        half(m, uv + 6)?,
    ])
}
fn screen(m: &Memory, addr: u32) -> Option<i32> {
    let x = m.plain_read32(addr)? as i32;
    (x.unsigned_abs() < 65536).then_some(x)
}

// The field title follows Flynn even while browsing another floor.
// MapNaviTable joins room categories to the same area names as the
// save previews. Floor numbers alone skip levels and can span two areas.
fn floor_names(
    rooms: &BTreeSet<u8>,
    cells: &BTreeSet<(u8, i32, i32)>,
    rows: impl Iterator<Item = (u8, u16)>,
    mut section: impl FnMut(u16) -> Option<String>,
) -> Option<String> {
    let mut names = Vec::new();
    for (id, sub) in rows {
        if !rooms.contains(&id)
            || cells
                .range((id, i32::MIN, i32::MIN)..=(id, i32::MAX, i32::MAX))
                .next()
                .is_none()
        {
            continue;
        }
        if let Some(label) = section(sub) {
            let label = label.trim_start_matches("- ").trim();
            if !label.is_empty() && !names.iter().any(|s| s == label) {
                names.push(label.to_owned());
            }
        }
    }
    (!names.is_empty()).then(|| names.join(" / "))
}

fn viewed_area(
    m: &Memory,
    atlas: u32,
    rooms: &BTreeSet<u8>,
    cells: &BTreeSet<(u8, i32, i32)>,
) -> Option<String> {
    let (base, count) = table(m, 43, 0, 20)?;
    let rows = (0..count.min(256)).filter_map(|i| {
        let row = base + i * 20;
        if u32::from(half(m, row)?) != atlas {
            return None;
        }
        Some((u8::try_from(half(m, row + 4)?).ok()?, half(m, row + 2)?))
    });
    floor_names(rooms, cells, rows, |sub| area_section(m, atlas as u16, sub))
}
// USA 0x231b74. Each Tokyo has its own eight-byte discovery record.
// All three mapnavi sheets use the same 316x399 crop and 5x7 grid.
const CITY_ATLASES: std::ops::RangeInclusive<u32> = 101..=103;

fn city_tiles(visible: u64, [ox, oy]: [i32; 2]) -> Vec<Tile> {
    (0..35)
        .filter(|i| visible & (1u64 << i) != 0)
        .map(|i| {
            let (x, y) = ((i % 5) * 64, (i / 5) * 64);
            Tile {
                origin: None,
                display: [ox + x, oy + y],
                tint: [255; 4],
                uv: [
                    x as u16,
                    y as u16,
                    64.min(316 - x) as u16,
                    64.min(399 - y) as u16,
                ],
            }
        })
        .collect()
}

// One overview pixel represents two pixels on the Tokyo sheet.
pub struct Overview {
    pub player: [i32; 2],
    pub window: Option<[i32; 4]>,
}
impl Overview {
    fn locate(tile: &Tile, [x, y]: [i32; 2]) -> Self {
        let left = i32::from(tile.uv[0]) - tile.display[0];
        let top = i32::from(tile.uv[1]) - tile.display[1];
        let [rx, ry] = Pane::FULL.half;
        let x0 = (left + 160 - rx).max(0) / 2;
        let y0 = (top + 120 - ry).max(0) / 2;
        let x1 = (left + 160 + rx + 1).min(317) / 2;
        let y1 = (top + 120 + ry + 1).min(400) / 2;
        Self {
            player: [(x + left).div_euclid(2), (y + top).div_euclid(2)],
            window: (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0]),
        }
    }
}
fn overview_pixels(
    sheet: &SheetImage,
    out: &mut Pixmap,
    tiles: &[Tile],
    [x, y]: [i32; 2],
) -> Option<()> {
    let tex = &sheet.pixels;
    let factor = sheet.scale as usize;
    if tex.width() < 316 * sheet.scale
        || tex.height() < 399 * sheet.scale
        || x < 0
        || y < 0
        || x + 158 > out.width() as i32
        || y + 200 > out.height() as i32
    {
        return None;
    }
    let stride = out.width() as usize;
    let pitch = tex.width() as usize;
    let data = out.pixels_mut();
    for t in tiles {
        let [u, v, w, h] = t.uv.map(usize::from);
        for j in (v..v + h).step_by(2) {
            let row = (y as usize + j / 2) * stride + x as usize;
            for i in (u..u + w).step_by(2) {
                let mid = factor / 2;
                let pixel = tex.pixels()[(j * factor + mid) * pitch + i * factor + mid];
                if pixel.alpha() != 0 {
                    data[row + i / 2] = pixel;
                }
            }
        }
    }
    Some(())
}

// USA 0x399f5c. Keep subpixel precision until after the pan.
// A projected marker may disappear while the explored road remains.
fn tokyo_origin(atlas: u32, x: f32, z: f32, pan: [f32; 2]) -> Option<[i32; 2]> {
    // The game multiplies by pre-rounded f32 scale factors before truncation.
    let (west, north, width, height) = match atlas {
        101 => (-25500., -18500., 29500., 38000.),
        102 => (-17000., -18000., 31000., 37000.),
        103 => (-17000., -19000., 30000., 37000.),
        _ => return None,
    };
    let left = pan[0] - ((x - west) * (317. / width) - 160.);
    let top = pan[1] - ((z - north) * (400. / height) - 120.);
    (left.abs() < 65536. && top.abs() < 65536.).then_some([left as i32, top as i32])
}

// USA 0x39f74c and 0x2891e0. The map task and even the texture can
// survive a failed analysis. Each alternate Tokyo has its own unlock.
fn analysis_failed(area: u32, section: u32, flag: impl FnOnce(u32) -> Option<bool>) -> bool {
    match area {
        19 => matches!(section, 6..=8),
        25..=30 | 102 => flag(324) == Some(false),
        31..=35 | 103 => flag(346) == Some(false),
        _ => false,
    }
}

impl Chart {
    // A closed Mapper may still be panned, zoomed out or on a different floor.
    pub fn local_minimap(&self) -> bool {
        !self.open
            && !self.failed
            && !self.city()
            && !self.zoomed_out
            && self.player == Some([160, 120])
    }
    pub fn city(&self) -> bool {
        CITY_ATLASES.contains(&self.atlas)
    }

    fn tokyo(m: &Memory, p: u32, atlas: u32) -> Option<Self> {
        let s = ptr(m, 0x43e2ac)?;
        let mask = s + 0xb63c + 8 * (atlas - 101);
        let visible = u64::from(m.plain_read32(mask)?) | (u64::from(byte(m, mask + 4)?) << 32);
        let title = string(m, p + 0x122a8, 96)?;
        let count = m.plain_read32(p + 0x5ac8)?;
        if count > 256 || title.is_empty() {
            return None;
        }
        let mut markers = Vec::new();
        let l = m
            .plain_read32(0x447e88)
            .filter(|v| (0x42b000..=0x4dafe0).contains(v) && v & 3 == 0)?;
        let float = |a| m.plain_read32(a).map(f32::from_bits);
        let pan = [float(p + 0x38)?, float(p + 0x3c)?];
        let offset = tokyo_origin(atlas, float(l + 0x1c)?, float(l + 0x24)?, pan)?;
        for i in 0..count {
            let t = p + 0xec8 + 76 * i;
            if half(m, t + 52)? == 0 || m.plain_read32(t)? != 19 {
                continue;
            }
            let id = half(m, t + 54)?;
            let (x, y) = (screen(m, t + 56)?, screen(m, t + 60)?);
            let (w, h) = (screen(m, t + 64)?, screen(m, t + 68)?);
            if !(7000..8000).contains(&id) || !(1..=64).contains(&w) || !(1..=64).contains(&h) {
                continue;
            }
            markers.push((id, [x, y, w, h], m.plain_read32(t + 72)?.to_be_bytes()));
        }
        let player = [
            screen(m, p + 0xbc0)? + number(m, p + 0x38)?,
            screen(m, p + 0xbc4)? + number(m, p + 0x3c)?,
        ];
        Some(Self {
            atlas,
            category: atlas as u8,
            title,
            failed: false,
            viewed: None,
            floor: 0,
            player: Some(player),
            heading: number(m, p + 24)?.rem_euclid(360),
            buttons: [false, false, true, false],
            pressed: [0; 4],
            zoomed_out: false,
            open: false,
            tiles: city_tiles(visible, offset),
            markers,
            cells: BTreeSet::new(),
        })
    }

    pub fn read(m: &Memory) -> Option<Self> {
        let p = ptr(m, 0x44cdf0)?;
        let atlas = m.plain_read32(p + 40)?;
        if analysis_failed(m.plain_read32(0x49f91c)?, m.plain_read32(0x49f920)?, |id| {
            let flags = ptr(m, 0x43e2ac)? + 0xb9a4;
            Some(byte(m, flags + id / 8)? & (1 << (id % 8)) != 0)
        }) {
            return Some(Self {
                atlas,
                failed: true,
                title: string(
                    m,
                    if crate::game::updated_tables(m) {
                        0x404c48
                    } else {
                        0x404cf0
                    },
                    46,
                )?,
                viewed: None,
                category: atlas as u8,
                player: None,
                floor: 0,
                buttons: [false; 4],
                pressed: [0; 4],
                zoomed_out: false,
                open: false,
                heading: 0,
                tiles: Vec::new(),
                markers: Vec::new(),
                cells: BTreeSet::new(),
            });
        }
        if CITY_ATLASES.contains(&atlas) {
            return Self::tokyo(m, p, atlas);
        }
        let category = byte(m, p + 0x12200)?;
        let floor = byte(m, p + 0xa0)? as i8;
        // The guest retains the last player position on another floor.
        let player = if byte(m, p + 0x1220c)? as i8 == floor {
            Some([screen(m, p + 0x12204)?, screen(m, p + 0x12208)?])
        } else {
            None
        };
        let zoomed_out = byte(m, ptr(m, 0x43e2ac)? + 0xb61a)? == 6;
        // The two zoom commands share one footprint. The outgoing
        // button can still be lit after the scale changes.
        let buttons =
            [0, if zoomed_out { 1 } else { 3 }, 2, 4].map(|i| byte(m, p + 0x12328 + i) == Some(1));
        let glow = |i: u32| byte(m, p + 0x96 + i).unwrap_or(0).min(4);
        let pressed = [glow(0), glow(1).max(glow(3)), glow(2), glow(4)];
        let heading = number(m, p + 24)?.rem_euclid(360);
        let count = m.plain_read32(p + 0x61f0)?;
        let marks = m.plain_read32(p + 0x5ac8)?;
        let coverage = m.plain_read32(p + 0x121f4)?;
        if !(1..100).contains(&atlas) || count > 24 || marks > 256 || coverage > 1024 {
            return None;
        }
        // Panning beyond the explored terrain must leave Center available.
        if count == 0 {
            return None;
        }
        let mut tiles = Vec::new();
        let mut markers = Vec::new();
        let mut on_floor = BTreeSet::new();
        // Draw active atlas markers above the masked rooms. Forest links
        // sit between two room grids and belong to neither of them.
        let rooms = (0..count).map(|i| (p + 0x5ad0 + i * 76, true));
        let marks = (0..marks).map(|i| (p + 0xec8 + i * 76, false));
        for (t, room) in rooms.chain(marks) {
            // The game culls off-screen rooms during a drag. Identify
            // the floor before culling, then require explored cells.
            if room && player.is_none() && byte(m, t + 6)? as i8 == floor {
                on_floor.insert(byte(m, t + 4)?);
            }
            if half(m, t + 52)? == 0 {
                continue;
            }
            let bank = m.plain_read32(t)?;
            let id = half(m, t + 54)?;
            let tint = m.plain_read32(t + 72)?.to_be_bytes();
            if bank == 51 {
                let Some(uv) = crop(m, atlas, id) else {
                    continue;
                };
                let origin = if room {
                    Some((byte(m, t + 4)?, number(m, t + 12)?, number(m, t + 16)?))
                } else {
                    None
                };
                tiles.push(Tile {
                    origin,
                    display: [screen(m, t + 56)?, screen(m, t + 60)?],
                    tint,
                    uv,
                });
            } else if !room && bank == 19 && (7000..8000).contains(&id) {
                let (w, h) = (screen(m, t + 64)?, screen(m, t + 68)?);
                if (1..=64).contains(&w) && (1..=64).contains(&h) {
                    markers.push((id, [screen(m, t + 56)?, screen(m, t + 60)?, w, h], tint));
                }
            }
        }
        let mut cells = BTreeSet::new();
        for i in 0..coverage {
            let t = p + 0x61f4 + i * 48;
            let state = m.plain_read32(t)?;
            if state & 65535 == 1 {
                cells.insert(((state >> 16) as u8, number(m, t + 12)?, number(m, t + 16)?));
            }
        }
        let title = string(m, p + 0x122a8, 96)?;
        // An unexplored adjacent floor still has live floor controls.
        if (player.is_some() && cells.is_empty()) || title.is_empty() {
            return None;
        }
        let viewed = player.is_none().then(|| {
            viewed_area(m, atlas, &on_floor, &cells).unwrap_or_else(|| "Another floor".into())
        });
        Some(Self {
            atlas,
            title,
            failed: false,
            viewed,
            category,
            player,
            floor,
            buttons,
            pressed,
            zoomed_out,
            open: false,
            heading,
            tiles,
            markers,
            cells,
        })
    }
}
#[derive(Default)]
pub struct Terrain {
    id: u32,
    texture: Option<SheetImage>,
}
impl Terrain {
    pub fn prepare(&mut self, t: &Title, m: &Memory, pack: Option<&zakuro_gpu::pack::Pack>) {
        let Some(id) = ptr(m, 0x44cdf0).and_then(|p| m.plain_read32(p + 40)) else {
            return;
        };
        if id == self.id {
            return;
        }
        let (bank, name) = if CITY_ATLASES.contains(&id) {
            ("mapnavi", format!("big_map{:03}", id - 100))
        } else if (1..=99).contains(&id) {
            ("automap", format!("am{id:03}"))
        } else {
            return;
        };
        self.id = id;
        self.texture = sheet_image(t, bank, &name, pack);
    }
    pub fn ready(&self, c: &Chart) -> bool {
        c.atlas == self.id && self.texture.is_some()
    }
    // The overview stays fixed while the guest pans. Use the exact revealed
    // tiles of the large pane, including partial tiles along the two edges.
    pub fn city_overview(&self, c: &Chart, out: &mut Pixmap, xy: [i32; 2]) -> Option<Overview> {
        if !c.city() || !self.ready(c) {
            return None;
        }
        let tex = self.texture.as_ref()?;
        let area = Overview::locate(c.tiles.first()?, c.player?);
        overview_pixels(tex, out, &c.tiles, xy)?;
        Some(area)
    }
    pub fn draw(&self, c: &Chart, out: &mut Pixmap, pane: Pane) {
        let Some(sheet) = self.texture.as_ref() else {
            return;
        };
        let tex = &sheet.pixels;
        let factor = sheet.scale as usize;
        let stride = out.width() as usize;
        let dst = out.data_mut().as_chunks_mut::<4>().0;
        let src = tex.data().as_chunks::<4>().0;
        let pitch = tex.width() as usize;
        let [cx, cy] = pane.center;
        let [rx, ry] = pane.half;
        let scale = pane.scale;
        for r in &c.tiles {
            let [u, v, sw, sh] = r.uv;
            let w = i32::from(sw & 0x7fff);
            let h = i32::from(sh & 0x7fff);
            let alpha = r.tint[3];
            if alpha == 0
                || w + u as i32 > (tex.width() / sheet.scale) as i32
                || h + v as i32 > (tex.height() / sheet.scale) as i32
            {
                continue;
            }
            let [left, top] = r.display;
            let (left, top) = (left - 160, top - 120);
            let unit = if c.zoomed_out { 12 } else { 24 };
            for dy in (-ry - top).max(0)..(ry - top).min(h) {
                let y = cy + scale * (top + dy);
                let sy = if sh & 0x8000 != 0 { h - 1 - dy } else { dy };
                let offset = ((v as usize + sy as usize) * pitch + u as usize) * factor;
                let mut cell = -1;
                let mut visible = false;
                for dx in (-rx - left).max(0)..(rx - left).min(w) {
                    if dx / unit != cell {
                        cell = dx / unit;
                        visible = r.origin.is_none_or(|(category, x, y)| {
                            c.cells
                                .contains(&(category, x + 24 * cell, y + 24 * (dy / unit)))
                        });
                    }
                    if !visible {
                        continue;
                    }
                    let sx = if sw & 0x8000 != 0 { w - 1 - dx } else { dx };
                    let x = cx + scale * (left + dx);
                    let start = y as usize * stride + x as usize;
                    let base = offset + sx as usize * factor;
                    if factor == 1 {
                        let texel = src[base];
                        if texel[3] == 0 {
                            continue;
                        }
                        let color = modulate(texel, [r.tint[0], r.tint[1], r.tint[2]]);
                        for row in 0..scale as usize {
                            let i = start + row * stride;
                            let block = &mut dst[i..i + scale as usize];
                            if alpha == 255 {
                                block.fill(color)
                            } else {
                                let a = u16::from(alpha);
                                for pixel in block {
                                    for j in 0..4 {
                                        pixel[j] = ((u16::from(color[j]) * a
                                            + u16::from(pixel[j]) * (255 - a)
                                            + 127)
                                            / 255)
                                            as u8;
                                    }
                                }
                            }
                        }
                        continue;
                    }
                    // Discovery lives in unflipped room space. Only the
                    // selected texel and its subpixels follow TTD flips.
                    for row in 0..scale as usize {
                        let dy = subpixel(row, scale as usize, factor, sh);
                        for col in 0..scale as usize {
                            let dx = subpixel(col, scale as usize, factor, sw);
                            overlay(
                                &mut dst[start + row * stride + col],
                                src[base + dy * pitch + dx],
                                r.tint,
                            );
                        }
                    }
                }
            }
        }
    }
}

fn subpixel(pos: usize, span: usize, scale: usize, bits: u16) -> usize {
    let v = (2 * pos + 1) * scale / (2 * span);
    if bits & 0x8000 != 0 {
        scale - 1 - v
    } else {
        v
    }
}

// HD replacements can have translucent antialiased edges. Modulate
// premultiplied channels only once before blending onto the opaque map.
fn overlay(dst: &mut [u8; 4], src: [u8; 4], tint: [u8; 4]) {
    let alpha = (u32::from(src[3]) * u32::from(tint[3]) + 127) / 255;
    if alpha == 0 {
        return;
    }
    for j in 0..3 {
        let v = (u32::from(src[j]) * u32::from(tint[j]) * u32::from(tint[3]) + 32512) / 65025;
        dst[j] = (v + (u32::from(dst[j]) * (255 - alpha) + 127) / 255).min(255) as u8;
    }
    dst[3] = (alpha + (u32::from(dst[3]) * (255 - alpha) + 127) / 255) as u8;
}

/// A made-up floor and a map of it.
#[cfg(test)]
pub(crate) fn sample() -> (Terrain, Chart) {
    let mut pixels = Pixmap::new(192, 144).unwrap();
    for (i, p) in pixels.data_mut().chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % 192, i / 192);
        p.copy_from_slice(&[(x * 5) as u8, (y * 7) as u8, (x ^ y) as u8, 255]);
    }
    let terrain = Terrain {
        id: 13,
        texture: Some(SheetImage { pixels, scale: 1 }),
    };
    let tile = |display, tint| Tile {
        origin: None,
        display,
        tint,
        uv: [0, 0, 192, 144],
    };
    let chart = Chart {
        atlas: 13,
        title: "Naraku 1st Stratum".into(),
        failed: false,
        viewed: None,
        category: 81,
        player: Some([160, 120]),
        floor: 1,
        buttons: [true; 4],
        pressed: [0; 4],
        zoomed_out: false,
        open: false,
        heading: 0,
        tiles: vec![tile([70, 60], [255; 4]), tile([120, 90], [0, 255, 0, 128])],
        markers: vec![(7001, [130, 100, 12, 12], [255; 4])],
        cells: BTreeSet::new(),
    };
    (terrain, chart)
}

#[derive(Clone, Copy)]
pub struct Pane {
    pub center: [i32; 2],
    pub half: [i32; 2],
    pub scale: i32,
}
impl Pane {
    pub const MINI: Self = Self {
        center: [1104, 211],
        half: [74, 51],
        scale: 2,
    };
    pub const FULL: Self = Self {
        center: [528, 360],
        half: [160, 102],
        scale: 3,
    };
    /// The same on a canvas so many times as fine.
    pub fn finer(self, times: i32) -> Self {
        Self {
            center: self.center.map(|v| v * times),
            scale: self.scale * times,
            ..self
        }
    }

    // Clip in map coordinates so a partially visible staircase keeps its
    // original scale and never writes into the title bar or the button rail.
    pub fn glyph(self, out: &mut Pixmap, image: &Pixmap, [x, y, w, h]: [i32; 4], tint: [u8; 4]) {
        let [rx, ry] = self.half;
        let (x, y) = (x - 160, y - 120);
        let scale = self.scale as usize;
        let stride = out.width() as usize;
        let dst = out.data_mut().as_chunks_mut::<4>().0;
        let src = image.data().as_chunks::<4>().0;
        let width = image.width() as usize;
        let height = image.height() as usize;
        let (left, top) = (
            self.center[0] + self.scale * x,
            self.center[1] + self.scale * y,
        );
        let rows = ((-ry - y).max(0) * self.scale)..((ry - y).min(h) * self.scale);
        let cols = ((-rx - x).max(0) * self.scale)..((rx - x).min(w) * self.scale);
        for dy in rows {
            let sy = subpixel(dy as usize, h as usize * scale, height, 0);
            for dx in cols.clone() {
                let sx = subpixel(dx as usize, w as usize * scale, width, 0);
                let dst = &mut dst[(top + dy) as usize * stride + (left + dx) as usize];
                overlay(dst, src[sy * width + sx], tint);
            }
        }
    }
}

// RGBA5551 carries the passage outline and doorway colors in RGB. Alpha
// alone describes visibility. Rooms also apply the discovery mask.
fn modulate(texel: [u8; 4], tint: [u8; 3]) -> [u8; 4] {
    let mut out = [255; 4];
    for i in 0..3 {
        out[i] = ((u16::from(texel[i]) * u16::from(tint[i]) + 127) / 255) as u8;
    }
    out
}

pub(crate) fn facing(heading: i32) -> usize {
    ((180 - heading.rem_euclid(360) + 22).div_euclid(45)).rem_euclid(8) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Both strata share the map sheet, so one rule covers their stairs.
    #[test]
    fn only_naraku_clears_to_its_fog() {
        use crate::game::View;
        let field = |atlas| {
            let (_, mut chart) = sample();
            chart.atlas = atlas;
            View::Field(chart, vec![])
        };
        assert_eq!(fog_backdrop(&field(NARAKU), 0.), PASSAGE_FOG);
        assert_eq!(fog_backdrop(&field(13), PASSAGE_FOG), 0.);
        assert_eq!(fog_backdrop(&View::Hidden, PASSAGE_FOG), PASSAGE_FOG);
        assert_eq!(fog_backdrop(&View::Hidden, 0.), 0.);
    }

    #[test]
    fn failed_analysis_tracks_the_current_world_even_when_tiles_are_loaded() {
        for area in [25, 30, 102] {
            assert!(analysis_failed(area, 1, |bit| Some(bit == 346)));
            assert!(!analysis_failed(area, 1, |bit| Some(bit == 324)));
        }
        for area in [31, 35, 103] {
            assert!(analysis_failed(area, 1, |bit| Some(bit == 324)));
            assert!(!analysis_failed(area, 1, |bit| Some(bit == 346)));
        }
        assert!(analysis_failed(19, 7, |_| None));
        assert!(!analysis_failed(19, 9, |_| None));
        assert!(!analysis_failed(101, 1, |_| Some(false)));
    }
    #[test]
    fn tokyo_discovery_moves_with_the_player_and_pan() {
        assert_eq!(
            tokyo_origin(101, -565., -4709., [0., 0.]),
            Some([-107, -25])
        );
        assert_eq!(
            tokyo_origin(101, -2378.6243, -4589.2515, [73., 43.]),
            Some([-15, 16])
        );
        assert_eq!(tokyo_origin(101, f32::NAN, 0., [0., 0.]), None);
        let tiles = city_tiles(0x6000, [-88, -26]);
        assert_eq!(tiles.len(), 2);
        assert_eq!(tiles[0].display, [104, 102]);
        assert_eq!(tiles[1].uv, [256, 128, 60, 64]);
        assert_eq!(city_tiles(1 << 34, [0, 0])[0].uv, [256, 384, 60, 15]);
    }
    #[test]
    fn tokyo_sheets_project_their_own_world_bounds() {
        for (atlas, west, north, east, south) in [
            (101, -25500., -18500., 4000., 19500.),
            (102, -17000., -18000., 14000., 19000.),
            (103, -17000., -19000., 13000., 18000.),
        ] {
            assert_eq!(tokyo_origin(atlas, west, north, [0.; 2]), Some([160, 120]));
            assert_eq!(
                tokyo_origin(atlas, east, south, [73., 43.]),
                Some([-84, -237])
            );
        }
        assert_eq!(tokyo_origin(102, 0., 0., [0.; 2]), Some([-13, -74]));
        assert_eq!(tokyo_origin(103, 0., 0., [0.; 2]), Some([-19, -85]));
        assert_eq!(tokyo_origin(104, 0., 0., [0.; 2]), None);
    }
    #[test]
    fn city_overview_shows_only_discovered_tiles_and_preserves_position_when_panned() {
        let mut tex = Pixmap::new(316, 399).unwrap();
        tex.fill(tiny_skia::Color::WHITE);
        let mut out = Pixmap::new(158, 200).unwrap();
        let tiles = city_tiles(0x6000 | (1 << 34), [-88, -26]);
        overview_pixels(
            &SheetImage {
                pixels: tex,
                scale: 1,
            },
            &mut out,
            &tiles,
            [0, 0],
        )
        .unwrap();
        assert_eq!(out.pixel(95, 64).unwrap().alpha(), 0);
        assert_eq!(out.pixel(96, 64).unwrap().alpha(), 255);
        assert_eq!(out.pixel(157, 199).unwrap().alpha(), 255);
        let here = Overview::locate(&tiles[0], [160, 120]);
        assert_eq!(here.player, [124, 73]);
        assert_eq!(here.window, Some([44, 22, 114, 102]));
        let moved = city_tiles(1 << 14, [312, -26]);
        let away = Overview::locate(&moved[0], [560, 120]);
        assert_eq!(away.player, here.player);
        assert_eq!(away.window, Some([0, 22, 4, 102]));
    }
    #[test]
    fn browsing_names_only_explored_sections_on_the_viewed_floor() {
        let rooms = BTreeSet::from([67, 68]);
        let mut cells = BTreeSet::from([(68, -24, 0), (69, 24, 0)]);
        let names = |cells: &BTreeSet<_>| {
            floor_names(
                &rooms,
                cells,
                [(67, 1), (68, 2), (68, 2), (69, 3)].into_iter(),
                |sub| {
                    Some(
                        ["", "- Floor of Fame", "- 1st Stratum", "- 2nd Stratum"][usize::from(sub)]
                            .into(),
                    )
                },
            )
        };
        assert_eq!(names(&cells).as_deref(), Some("1st Stratum"));
        cells.insert((67, 0, 48));
        assert_eq!(
            names(&cells).as_deref(),
            Some("Floor of Fame / 1st Stratum")
        );
        assert_eq!(names(&BTreeSet::new()), None);
    }
    #[test]
    fn relocated_sheets_follow_the_displayed_map() {
        assert!(map_sheet(*b"am010\0", 10));
        assert!(map_sheet(*b"am013\0", 13));
        assert!(map_sheet(*b"am009\0", 9));
        assert!(!map_sheet(*b"am013\0", 10));
        assert!(!map_sheet(*b"am_dum", 1));
    }
    #[test]
    fn active_links_fill_gaps_without_revealing_unexplored_rooms() {
        let mut texture = Pixmap::new(3, 1).unwrap();
        texture.fill(tiny_skia::Color::WHITE);
        let terrain = Terrain {
            id: 13,
            texture: Some(SheetImage {
                pixels: texture,
                scale: 1,
            }),
        };
        let chart = Chart {
            atlas: 13,
            title: String::new(),
            failed: false,
            viewed: None,
            category: 81,
            player: None,
            floor: 1,
            buttons: [false; 4],
            pressed: [0; 4],
            zoomed_out: false,
            open: false,
            heading: 0,
            tiles: vec![
                Tile {
                    origin: Some((81, 0, 0)),
                    display: [160, 120],
                    tint: [0, 255, 0, 255],
                    uv: [0, 0, 3, 1],
                },
                Tile {
                    origin: Some((80, 0, 0)),
                    display: [158, 120],
                    tint: [255; 4],
                    uv: [0, 0, 2, 1],
                },
                Tile {
                    origin: None,
                    display: [159, 120],
                    tint: [255, 0, 0, 255],
                    uv: [0, 0, 2, 1],
                },
            ],
            cells: BTreeSet::from([(81, 0, 0)]),
            markers: Vec::new(),
        };
        let pane = Pane {
            center: [2, 1],
            half: [2, 1],
            scale: 1,
        };
        let mut out = Pixmap::new(4, 2).unwrap();
        terrain.draw(&chart, &mut out, pane);
        assert_eq!(
            &out.data()[16..],
            &[0, 0, 0, 0, 255, 0, 0, 255, 255, 0, 0, 255, 0, 255, 0, 255]
        );
    }
    #[test]
    fn hd_sheet_mirrors_inside_the_discovered_cell() {
        let mut texture = Pixmap::new(96, 2).unwrap();
        for (i, p) in texture.data_mut().chunks_exact_mut(4).enumerate() {
            p.copy_from_slice(&[i as u8, 0, 0, 255]);
        }
        let terrain = Terrain {
            id: 1,
            texture: Some(SheetImage {
                pixels: texture,
                scale: 2,
            }),
        };
        let mut c = Chart {
            atlas: 1,
            title: String::new(),
            failed: false,
            viewed: None,
            category: 1,
            player: None,
            floor: 1,
            buttons: [false; 4],
            pressed: [0; 4],
            zoomed_out: false,
            open: false,
            heading: 0,
            markers: vec![],
            cells: BTreeSet::from([(1, 0, 0)]),
            tiles: vec![Tile {
                origin: Some((1, 0, 0)),
                display: [160, 120],
                tint: [255; 4],
                uv: [0, 0, 48, 1],
            }],
        };
        let pane = Pane {
            center: [0, 0],
            half: [48, 1],
            scale: 2,
        };
        for (x, y) in [(0, 0), (0x8000, 0), (0, 0x8000), (0x8000, 0x8000)] {
            c.tiles[0].uv = [0, 0, 48 | x, 1 | y];
            let mut out = Pixmap::new(96, 2).unwrap();
            terrain.draw(&c, &mut out, pane);
            for (i, p) in out.data().chunks_exact(4).enumerate() {
                let col = i % 96;
                let row = i / 96;
                if col >= 48 {
                    assert_eq!(p, [0; 4]);
                    continue;
                }
                let sx = if x == 0 { col } else { 95 - col };
                let sy = if y == 0 { row } else { 1 - row };
                assert_eq!(p, [(sy * 96 + sx) as u8, 0, 0, 255]);
            }
        }
    }

    #[test]
    fn map_retains_outline_and_doors() {
        let tone = [181, 255, 132];
        assert_eq!(modulate([255; 4], tone), [181, 255, 132, 255]);
        assert_eq!(modulate([82, 82, 82, 255], tone), [58, 82, 42, 255]);
        assert_eq!(modulate([0, 90, 189, 255], tone), [0, 90, 98, 255]);
    }
    #[test]
    fn compass_starts_at_north_and_wraps() {
        assert_eq!(
            [180, 135, 90, 45, 0, -45, -90, -135].map(facing),
            [0, 1, 2, 3, 4, 5, 6, 7]
        );
        assert_eq!(facing(359), facing(0));
        assert_eq!(facing(22), 4);
        assert_eq!(facing(23), 3);
    }

    #[test]
    fn marker_edges_use_original_texels_and_live_layer_color() {
        let mut image = Pixmap::new(2, 1).unwrap();
        image
            .data_mut()
            .copy_from_slice(&[0, 0, 0, 255, 255, 255, 255, 255]);
        let mut out = Pixmap::new(1280, 720).unwrap();
        out.fill(tiny_skia::Color::BLACK);
        let bounds = [-1, 18, 2, 1];
        Pane::FULL.glyph(&mut out, &image, bounds, [255, 255, 255, 153]);
        let row = (54 * 1280 + 48) * 4;
        assert_eq!(&out.data()[row - 4..row], &[0, 0, 0, 255]);
        assert_eq!(&out.data()[row..row + 4], &[153, 153, 153, 255]);
        assert_eq!(&out.data()[row + 12..row + 16], &[0, 0, 0, 255]);
        Pane::FULL.glyph(&mut out, &image, bounds, [180, 255, 131, 255]);
        assert_eq!(&out.data()[row..row + 4], &[180, 255, 131, 255]);
    }
}
