//! Field HUD. Use the displayed atlas, rooms and visibility cells together.
//! The destination can change several ticks before a new floor is ready.
use crate::game::{ptr, string};
use crate::pages::{byte, half};
use std::collections::BTreeSet;
use tiny_skia::Pixmap;
use zakuro_core::memory::Memory;
use zakuro_fs::Title;

#[derive(Debug, PartialEq, Clone)]
pub struct Room {
    category: u8,
    x: i32,
    y: i32,
    uv: [u16; 4],
}
#[derive(Debug, PartialEq, Clone)]
pub struct Chart {
    pub atlas: u32,
    pub title: String,
    pub category: u8,
    pub x: i32,
    pub y: i32,
    pub heading: i32,
    rooms: Vec<Room>,
    pub markers: Vec<(u16, i32, i32)>,
    cells: BTreeSet<(u8, i32, i32)>,
}
fn number(m: &Memory, at: u32) -> Option<i32> {
    let n = f32::from_bits(m.plain_read32(at)?);
    (n.is_finite() && n.abs() < 32768.).then(|| n.round() as i32)
}
fn crop(m: &Memory, bank: u32, sprite: u16) -> Option<[u16; 4]> {
    let root = ptr(m, 0x44ea28)?;
    let archive = ptr(m, root + bank * 24)?;
    let group = ptr(m, archive)?;
    let array = ptr(m, group + u32::from(sprite / 1000) * 32 + 4)?;
    let uv = ptr(m, array)? + u32::from(sprite % 1000) * 20;
    Some([
        half(m, uv)?,
        half(m, uv + 2)?,
        half(m, uv + 4)?,
        half(m, uv + 6)?,
    ])
}
impl Chart {
    pub fn read(m: &Memory) -> Option<Self> {
        let p = ptr(m, 0x44cdf0)?;
        let atlas = m.plain_read32(p + 40)?;
        let category = byte(m, p + 0x12200)?;
        let x = m.plain_read32(p + 0xbc0)? as i32;
        let y = m.plain_read32(p + 0xbc4)? as i32;
        let heading = number(m, p + 24)?.rem_euclid(360);
        let count = m.plain_read32(p + 0x61f0)?;
        let marks = m.plain_read32(p + 0x5ac8)?;
        let coverage = m.plain_read32(p + 0x121f4)?;
        if !(1..100).contains(&atlas)
            || count > 24
            || marks > 256
            || coverage > 1024
            || x.unsigned_abs() > 65536
            || y.unsigned_abs() > 65536
        {
            return None;
        }
        let mut rooms = Vec::new();
        for i in 0..count {
            let r = p + 0x5ad0 + i * 76;
            if half(m, r + 52)? == 0 || m.plain_read32(r)? != 51 {
                continue;
            }
            let Some(uv) = crop(m, 51, half(m, r + 8)?) else {
                continue;
            };
            rooms.push(Room {
                category: byte(m, r + 4)?,
                x: number(m, r + 12)?,
                y: number(m, r + 16)?,
                uv,
            })
        }
        if rooms.is_empty() {
            return None;
        }
        let mut markers = Vec::new();
        for i in 0..marks {
            let t = p + 0xec8 + 76 * i;
            if half(m, t + 52)? == 0 || m.plain_read32(t)? != 19 {
                continue;
            }
            let (w, h) = (number(m, t + 20)?, number(m, t + 24)?);
            if (1..=64).contains(&w) && (1..=64).contains(&h) {
                markers.push((
                    match half(m, t + 54)? {
                        current @ 7000..=7999 => current,
                        _ => half(m, t + 8)?,
                    },
                    number(m, t + 12)? + w / 2,
                    number(m, t + 16)? + h / 2,
                ))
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
        if cells.is_empty() || title.is_empty() {
            return None;
        }
        Some(Self {
            atlas,
            title,
            category,
            x,
            y,
            heading,
            rooms,
            markers,
            cells,
        })
    }
}
#[derive(Default)]
pub struct Terrain {
    id: u32,
    texture: Option<Pixmap>,
}
impl Terrain {
    pub fn prepare(&mut self, t: &Title, m: &Memory) {
        let Some(id) = ptr(m, 0x44cdf0).and_then(|p| m.plain_read32(p + 40)) else {
            return;
        };
        if id == self.id || !(1..100).contains(&id) {
            return;
        }
        self.id = id;
        self.texture = crate::iv_art::read(t, &format!("tex/stex/automap/am{id:03}.cmp"))
            .and_then(|data| crate::iv_art::stex(&data));
    }
    pub fn ready(&self, c: &Chart) -> bool {
        c.atlas == self.id && self.texture.is_some()
    }
    pub fn draw(&self, c: &Chart, out: &mut Pixmap, [cx, cy]: [i32; 2]) {
        let Some(tex) = self.texture.as_ref() else {
            return;
        };
        let stride = out.width() as usize;
        let dst = out.data_mut().as_chunks_mut::<4>().0;
        let src = tex.data().as_chunks::<4>().0;
        let pitch = tex.width() as usize;
        for r in &c.rooms {
            let [u, v, sw, sh] = r.uv;
            let w = i32::from(sw & 0x7fff);
            let h = i32::from(sh & 0x7fff);
            let tint = if c.category == r.category {
                [181, 246, 111, 255]
            } else {
                [125, 149, 159, 255]
            };
            if w + u as i32 > tex.width() as i32 || h + v as i32 > tex.height() as i32 {
                continue;
            }
            for dy in (c.y - r.y - 51).max(0)..(c.y - r.y + 51).min(h) {
                let y = cy + 2 * (r.y + dy - c.y);
                let sy = if sh & 0x8000 != 0 { h - 1 - dy } else { dy };
                let offset = (v as usize + sy as usize) * pitch + u as usize;
                let mut cell = -1;
                let mut visible = false;
                for dx in (c.x - r.x - 74).max(0)..(c.x - r.x + 74).min(w) {
                    if dx / 24 != cell {
                        cell = dx / 24;
                        visible =
                            c.cells
                                .contains(&(r.category, r.x + 24 * cell, r.y + 24 * (dy / 24)));
                    }
                    if !visible {
                        continue;
                    }
                    let sx = if sw & 0x8000 != 0 { w - 1 - dx } else { dx };
                    if src[offset + sx as usize][3] == 0 {
                        continue;
                    }
                    let x = cx + 2 * (r.x + dx - c.x);
                    let i = y as usize * stride + x as usize;
                    dst[i..i + 2].fill(tint);
                    dst[i + stride..i + stride + 2].fill(tint);
                }
            }
        }
    }
}
