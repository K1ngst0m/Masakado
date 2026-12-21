//! IV USA Camp > Burroughs > Play Log. Only published records appear, in
//! guest order. The visible start can move independently of the cursor.
use crate::game::{decode_with, ptr, Action, View};
use crate::pages::{half, table};
use zakuro_core::memory::Memory;

#[derive(Debug, Clone, PartialEq)]
pub struct PlayLog {
    pub escort: Option<crate::battle::Partner>,
    pub first: usize,
    pub count: usize,
    pub lines: Vec<(String, String)>,
    pub keys: Vec<Action>,
}

fn display(value: u32, timed: bool, unit: &str) -> String {
    if timed {
        format!("{}H {}M", value / 3600, value / 60 % 60)
    } else if unit.is_empty() || unit == "0" {
        value.to_string()
    } else {
        format!("{value} {unit}")
    }
}

impl PlayLog {
    pub fn read(m: &Memory) -> Option<View> {
        let c = ptr(m, 0x43da90)?;
        if m.plain_read32(c + 0x18)? != 44 {
            return None;
        }
        let p = ptr(m, 0x43dd08)?;
        let (base, n) = table(m, 55, 0, 64)?;
        let count = m.plain_read32(p + 0x2f8)?;
        let first = m.plain_read32(p + 0x300)?;
        if n != 43
            || !(1..=n).contains(&count)
            || first > count.saturating_sub(5)
            || m.plain_read32(p + 0x2ec)? != 5
        {
            return None;
        }
        let mut lines = Vec::with_capacity(5);
        for i in first..(first + 5).min(count) {
            let id = u32::from(half(m, p + 0x424 + i * 2)?);
            if id >= n {
                return None;
            }
            let row = base + id * 64;
            // Record 11 crosses a memory page in the plaza. Read aligned
            // words so the label at +2 never needs a cross-page read.
            let mut raw = [0u8; 64];
            for (j, bytes) in raw.chunks_exact_mut(4).enumerate() {
                bytes.copy_from_slice(&m.plain_read32(row + 4 * j as u32)?.to_le_bytes());
            }
            let text =
                |bytes: &[u8]| decode_with(m, bytes.split(|&b| b == 0).next().unwrap_or_default());
            let label = text(&raw[2..55]);
            if label.is_empty() {
                return None;
            }
            let unit = text(&raw[55..63]);
            let value = m.plain_read32(p + 0x35c + id * 4)?;
            lines.push((label, display(value, raw[63] != 0, &unit)));
        }
        let keys = match crate::game::read_actions(m, true) {
            Some(View::Actions(k)) => k,
            _ => Vec::new(),
        };
        Some(View::PlayLog(Self {
            escort: ptr(m, 0x43e2ac).and_then(|s| crate::battle::Partner::escort(m, s)),
            first: first as usize,
            count: count as usize,
            lines,
            keys,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn time_currency_and_zero_suffix() {
        assert_eq!(display(9756, true, "0"), "2H 42M");
        assert_eq!(display(1333, true, "0"), "0H 22M");
        assert_eq!(display(4020, false, "Macca"), "4020 Macca");
        assert_eq!(display(11624, false, "0"), "11624");
        assert_eq!(display(56, false, "time(s)"), "56 time(s)");
    }
}
