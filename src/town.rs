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
/// As Camp closes the game has the town ready for two ticks, then puts it
/// away to bring it in properly. On the way to another area it has the next
/// list ready long before that, while the screen is still dark.
#[derive(Default)]
pub struct Return {
    since: Option<u64>,
}

impl Return {
    /// Ticks after which the town is taken as it is.
    const LATEST: u64 = 60;

    pub fn settle(&mut self, view: &mut View, m: &Memory, tick: u64) {
        let camp = ptr(m, 0x43da90).is_some();
        let phase = Town::task(m).and_then(|t| m.plain_read32(t + 0x28));
        let strip = ptr(m, 0x43da2c).and_then(|root| crate::pages::byte(m, root + 0x10));
        self.step(view, [camp, strip == Some(1)], phase, tick);
    }

    fn step(&mut self, view: &mut View, [camp, away]: [bool; 2], phase: Option<u32>, tick: u64) {
        // A place was chosen (6) and the game is on its way there.
        let left = matches!(phase, Some(6 | 0x10..));
        let loading = matches!(phase, Some(2..=4)) && self.since.is_some();
        if camp || left || loading {
            self.since = Some(tick);
        }
        let Some(since) = self.since.filter(|_| !camp) else {
            return;
        };
        let town = matches!(view, View::Town(_));
        if tick.saturating_sub(since) > Self::LATEST || (away && !town) {
            self.since = None;
        } else if town {
            *view = View::Hidden;
        }
    }
}

impl Town {
    fn task(m: &Memory) -> Option<u32> {
        ptr(m, ptr(m, 0x44cfd4)? + 8)
    }

    /// Its table while it is on show, also behind the Camp menu.
    fn table(m: &Memory) -> Option<u32> {
        let t = Self::task(m)?;
        matches!(m.plain_read32(t + 0xac)?, 6 | 7).then_some(t)
    }

    pub fn behind(m: &Memory) -> bool {
        Self::table(m).is_some()
    }

    pub fn read(m: &Memory) -> Option<Self> {
        let t = Self::table(m)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_town_waits_until_it_really_comes_back() {
        let town = || {
            View::Town(Town {
                area: 0,
                rows: vec![],
                row: 0,
                image: None,
                help: Default::default(),
                keys: vec![],
            })
        };
        let mut r = Return::default();
        let shown = |r: &mut Return, mut view, camp, away, tick| {
            r.step(&mut view, [camp, away], None, tick);
            matches!(view, View::Town(_))
        };
        assert!(shown(&mut r, town(), false, false, 1));
        shown(&mut r, View::Hidden, true, false, 10);
        // As recorded: two ticks of it, one with its keys already leaving.
        assert!(!shown(&mut r, town(), false, false, 11));
        assert!(!shown(&mut r, town(), false, true, 12));
        assert!(!shown(&mut r, View::Hidden, false, true, 13));
        assert!(shown(&mut r, town(), false, false, 40));
        // Whatever happens, it is not kept away for long.
        shown(&mut r, View::Hidden, true, false, 50);
        assert!(!shown(&mut r, town(), false, false, 110));
        assert!(shown(&mut r, town(), false, false, 111));
    }

    #[test]
    fn the_next_area_waits_for_its_scene() {
        // As recorded from the plaza to the castle: first tick, whether the
        // game's list is there and put away, its phase, and what to show.
        const PLAZA: [(u64, bool, bool, u32, bool); 13] = [
            (1119, false, false, 1, false),
            (1122, false, true, 2, false),
            (1123, false, true, 3, false),
            (1148, true, false, 4, true),
            (1150, true, false, 5, true),
            (1434, true, false, 6, false),
            (1474, true, false, 5, false),
            (1476, true, false, 0x10, false),
            (1499, true, false, 2, false),
            (1500, true, false, 3, false),
            (1529, true, false, 4, false),
            (1531, false, true, 5, false),
            (1555, true, false, 5, true),
        ];
        let mut r = Return::default();
        for (i, &(start, there, away, phase, want)) in PLAZA.iter().enumerate() {
            let end = PLAZA.get(i + 1).map_or(start + 200, |v| v.0);
            for tick in start..end {
                let mut view = View::Hidden;
                if there {
                    view = View::Town(Town {
                        area: 0,
                        rows: vec![],
                        row: 0,
                        image: None,
                        help: Default::default(),
                        keys: vec![],
                    });
                }
                r.step(&mut view, [false, away], Some(phase), tick);
                assert_eq!(matches!(view, View::Town(_)), want, "tick {tick}");
            }
        }
    }
}
