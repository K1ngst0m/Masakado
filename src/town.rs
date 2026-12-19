//! Mikado uses a filtered list of pointers into MikadoTable, including repeated labels.
use crate::game::{actions, ptr, string, Action, View};
use crate::iv_art::{read, stex};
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
pub fn preview(t: &Title, id: u16) -> Option<Pixmap> {
    if id > 32 {
        return None;
    }
    let data = read(t, &format!("tex/stex/mikadomenu/mikadoplace_{id:02}.stex"))?;
    unpack(&stex(&data)?)
}
fn unpack(src: &Pixmap) -> Option<Pixmap> {
    if src.width() != 128 || src.height() != 128 {
        return None;
    }
    let mut out = Pixmap::new(160, 96)?;
    for (y, row) in out.pixels_mut().chunks_exact_mut(160).enumerate() {
        row[..128].copy_from_slice(&src.pixels()[128 * y..128 * y + 128]);
        // Three 32x32 tiles along the bottom form the rightmost 32 columns.
        let p = (96 + y % 32) * 128 + y / 32 * 32;
        row[128..].copy_from_slice(&src.pixels()[p..p + 32]);
    }
    Some(out)
}
