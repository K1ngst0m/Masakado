//! Mikado uses a filtered list of pointers into MikadoTable, including repeated labels.
use crate::game::{actions, ptr, string, Action, View};
use crate::iv_art::sheet_image;
use crate::pages::half;
use tiny_skia::Pixmap;
use zakuro_core::memory::Memory;
use zakuro_fs::Title;

#[derive(Debug, Clone, PartialEq)]
pub struct Town {
    pub area: u32,
    pub rows: Vec<String>,
    pub row: usize,
    pub image: Option<u16>,
    pub help: [String; 2],
    pub keys: Vec<Action>,
}
impl Town {
    pub fn read(m: &Memory) -> Option<Self> {
        let t = ptr(m, ptr(m, 0x44cfd4)? + 8)?;
        if !matches!(m.plain_read32(t + 0xac)?, 6 | 7) {
            return None;
        }
        // Mikado keeps its cursor and destination table while Camp owns
        // the screen, even across transitions with no active child.
        if ptr(m, 0x43da90).is_some() {
            return None;
        }
        let area = m.plain_read32(t + 0x3c)?;
        let count = m.plain_read32(t + 0xbc)?;
        let row = m.plain_read32(t + 0xcc)?;
        if !(1..=20).contains(&count) || m.plain_read32(t + 0x5c8)? != count || row >= count {
            return None;
        }
        let table = ptr(m, 0x493b60)?;
        let end = table.checked_add(m.plain_read32(0x493b64)?)?;
        if m.plain_read32(table)? != u32::from_le_bytes(*b"TBCR") || end <= table {
            return None;
        }
        let root = ptr(m, 0x43da2c)?;
        let Some(View::Actions(keys)) = actions(m) else {
            return None;
        };
        let mut rows = Vec::with_capacity(count as usize);
        let mut image = None;
        for i in 0..count {
            let e = ptr(m, t + 0x5cc + 4 * i)?;
            if e < table || e.checked_add(208)? > end {
                return None;
            }
            let name = string(m, e, 32)?;
            if name.is_empty() {
                return None;
            }
            rows.push(name);
            if i == row {
                image = half(m, e + 0x5a).filter(|v| *v <= 32)
            }
        }
        let help = [string(m, root + 0x4d0, 64)?, string(m, root + 0x510, 64)?];
        Some(Self {
            area,
            rows,
            row: row as usize,
            image,
            help,
            keys,
        })
    }
}
pub fn preview(t: &Title, id: u16, pack: Option<&zakuro_gpu::pack::Pack>) -> Option<Pixmap> {
    if id > 32 {
        return None;
    }
    let img = sheet_image(t, "mikadomenu", &format!("mikadoplace_{id:02}"), pack)?;
    unpack(&img.pixels)
}
fn unpack(src: &Pixmap) -> Option<Pixmap> {
    if !src.width().is_multiple_of(128) || src.width() != src.height() {
        return None;
    }
    let scale = src.width() / 128;
    let mut out = Pixmap::new(160 * scale, 96 * scale)?;
    let block = 32 * scale as usize;
    let pitch = src.width() as usize;
    for (y, row) in out.pixels_mut().chunks_exact_mut(block * 5).enumerate() {
        row[..pitch].copy_from_slice(&src.pixels()[pitch * y..pitch * (y + 1)]);
        // Three 32x32 tiles along the bottom form the rightmost 32 columns.
        let p = (3 * block + y % block) * pitch + y / block * block;
        row[pitch..].copy_from_slice(&src.pixels()[p..p + block]);
    }
    Some(out)
}

#[cfg(test)]
#[test]
fn scaled_preview_reassembles_all_three_side_tiles() {
    for scale in [1usize, 4] {
        let mut image = Pixmap::new(128 * scale as u32, 128 * scale as u32).unwrap();
        for (i, p) in image.data_mut().chunks_exact_mut(4).enumerate() {
            let x = i % (128 * scale);
            let y = i / (128 * scale);
            p.copy_from_slice(&[(x / scale) as u8, (y / scale) as u8, (x % scale) as u8, 255]);
        }
        let out = unpack(&image).unwrap();
        for (i, p) in out.data().chunks_exact(4).enumerate() {
            let x = i % (160 * scale);
            let y = i / (160 * scale);
            let (u, v) = if x < 128 * scale {
                (x / scale, y / scale)
            } else {
                ((y / scale / 32) * 32 + x / scale - 128, 96 + y / scale % 32)
            };
            assert_eq!(p, [u as u8, v as u8, (x % scale) as u8, 255]);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Terminal {
    pub origin: String,
    pub rows: Vec<String>,
    pub first: usize,
    pub count: usize,
    pub row: usize,
    pub keys: Vec<Action>,
    pub help: [String; 2],
}

fn terminal_window(count: usize, first: usize, row: usize) -> Option<std::ops::Range<usize>> {
    if !(1..=20).contains(&count) || first >= count || row >= (count - first).min(10) {
        return None;
    }
    Some(first..count.min(first + 10))
}

impl Terminal {
    pub fn read(m: &Memory) -> Option<View> {
        use crate::pages::byte;
        // The terminal task survives travel. The grid remains populated
        // under Burroughs's dialogue and is also used by sort menus.
        let t = ptr(m, 0x432ce0)?;
        let g = ptr(m, 0x43dd24)?;
        let phase = m.plain_read32(t + 0x10)?;
        let confirmed = match (phase, m.plain_read32(g + 0x744)?) {
            (6, 2) => false,
            // A locks the grid several ticks before Burroughs speaks.
            // B closes it via state 4 and must not show a destination.
            (6 | 98, 3) => true,
            _ => return None,
        };
        if byte(m, g + 0x74e)? != 2 {
            return None;
        }
        let count = m.plain_read32(g + 0x754)? as usize;
        if m.plain_read32(t + 0x5e4)? as usize != count {
            return None;
        }
        let first = m.plain_read32(g + 0x7ac)? as usize;
        let row = m.plain_read32(g + 0x7a8)? as usize;
        let window = terminal_window(count, first, row)?;
        let index = u32::from(byte(m, t + 9)?);
        if index >= 20 {
            return None;
        }
        const BASE: u32 = 0x432cf8;
        // The first terminal (key 61) uses the saved name on both
        // ends of the trip. The independent help line still says Mikado.
        let station = |record: u32, custom: bool| {
            let name = if custom {
                string(m, ptr(m, 0x43e2ac)? + 0x1f8e8, 24)?
            } else {
                string(m, record + 6, 26)?
            };
            (!name.is_empty()).then_some(name)
        };
        let origin = station(BASE + 36 * index, index == 0)?;
        let mut rows = Vec::with_capacity(window.len());
        for i in window {
            let key = byte(m, g + 0x758 + i as u32)?;
            let record = m.plain_read32(t + 0x594 + 4 * i as u32)?;
            let offset = record.checked_sub(BASE)?;
            if offset >= 20 * 36 || offset % 36 != 0 {
                return None;
            }
            rows.push(station(record, key == 61)?);
        }
        if confirmed {
            let keys = match actions(m) {
                Some(View::Actions(keys)) if phase == 98 => keys,
                _ => Vec::new(),
            };
            return Some(View::Transit(rows.swap_remove(row), keys));
        }
        let root = ptr(m, 0x43da2c)?;
        let View::Actions(keys) = crate::game::read_actions(m, true)? else {
            return None;
        };
        if !keys.iter().any(|a| a.1 == "Exit") || !keys.iter().any(|a| a.1 == "OK") {
            return None;
        }
        let help = [0x4d0, 0x510].map(|off| string(m, root + off, 64).unwrap_or_default());
        Some(View::Terminal(Self {
            origin,
            rows,
            first,
            count,
            row,
            keys,
            help,
        }))
    }
}

#[test]
fn terminal_cursor_is_relative_to_the_visible_rows() {
    assert_eq!(terminal_window(1, 0, 0), Some(0..1));
    assert_eq!(terminal_window(15, 4, 9), Some(4..14));
    assert_eq!(terminal_window(15, 5, 10), None);
    assert_eq!(terminal_window(0, 0, 0), None);
    assert_eq!(terminal_window(15, usize::MAX, 0), None);
}
