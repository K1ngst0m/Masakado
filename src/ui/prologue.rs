//! The opening voice-over calls the event's voice command without a text
//! window. Read the active message, including localized text, from the game.
use crate::game::{bytes, decode_with, ptr, View};
use zakuro_core::memory::Memory;

#[derive(Default)]
pub(super) struct Subtitles {
    active: Option<(u32, u32)>,
    lines: Vec<String>,
}

fn cue(m: &Memory) -> Option<(u32, u32)> {
    let event = ptr(m, 0x44de80)?;
    if m.plain_read32(event)? != u32::from_le_bytes(*b"e001")
        || m.plain_read32(event + 4)? != u32::from_le_bytes(*b"_01\0")
    {
        return None;
    }
    // The script cursor stays on either the voice instruction or its
    // following wait. The later dialogue uses a real text window.
    let code = ptr(m, event + 0xb8)?;
    let pc = m.plain_read32(event + 0x18)?;
    if !(1..128).contains(&pc) {
        return None;
    }
    let op = code + 4 * pc;
    let voice = match m.plain_read32(op)? {
        0x360008 => op,
        0x0c0008 if pc >= 3 && m.plain_read32(op - 8)? == 0x360008 => op - 8,
        _ => return None,
    };
    let push = m.plain_read32(voice - 4)?;
    let index = push >> 16;
    if push as u16 != 0x1d || index >= 6 {
        return None;
    }
    Some((ptr(m, event + 0xc0)?, index))
}

fn body(msg: &[u8]) -> Option<&[u8]> {
    let pos = msg.windows(6).position(|v| v == [0xf8, 0x13, 0, 0, 0, 0])?;
    let text = msg.get(pos + 10..)?;
    let end = text.chunks_exact(2).position(|v| v == [0xff, 0xff])?;
    Some(&text[..end * 2])
}

fn lines(m: &Memory, table: u32, index: u32) -> Option<Vec<String>> {
    if m.plain_read32(table + 4)? != u32::from_le_bytes(*b"MSG2")
        || index >= m.plain_read32(table + 16)?
    {
        return None;
    }
    let entry = table + 32 + index * 16;
    let len = m.plain_read32(entry + 4)?;
    let offset = m.plain_read32(entry + 8)?;
    if !(12..=1024).contains(&len) || offset.checked_add(len)? > m.plain_read32(table + 12)? {
        return None;
    }
    let raw = bytes(m, table.checked_add(offset)?, len as usize)?;
    let mut out = Vec::new();
    let text = body(&raw)?;
    let mut start = 0;
    for (i, pair) in text.chunks_exact(2).enumerate() {
        if pair == [0xf8, 1] {
            if start < i * 2 {
                out.push(decode_with(m, &text[start..i * 2]));
            }
            start = i * 2 + 2;
        } else if pair[0] == 0xf8 {
            return None;
        }
    }
    if start < text.len() {
        out.push(decode_with(m, &text[start..]));
    }
    (out.len() <= 4).then_some(out)
}

impl Subtitles {
    pub(super) fn sample(&mut self, m: &Memory, view: &View) -> bool {
        let next = if matches!(view, View::Actions(_)) {
            cue(m)
        } else {
            None
        };
        if next == self.active {
            return false;
        }
        self.active = next;
        self.lines = next.and_then(|(p, i)| lines(m, p, i)).unwrap_or_default();
        true
    }
}

impl super::Ui {
    pub(super) fn prologue(&mut self) {
        let lines = std::mem::take(&mut self.subtitles.lines);
        if lines.is_empty() {
            return;
        }
        let height = 40;
        let width = lines
            .iter()
            .filter_map(|s| self.iv_font.text_width(s, height))
            .max()
            .unwrap_or(960)
            .clamp(440, 1100);
        let y = 622 - height * lines.len() as i32;
        self.rect(
            [640 - width / 2 - 26, y - 12, width + 52, 622 - y + 24],
            0x050710,
            192,
        );
        for (i, line) in lines.iter().enumerate() {
            self.iv_text(
                [90, y + i as i32 * height, 1100, height],
                0xffffff,
                line,
                0.5,
            );
        }
        self.subtitles.lines = lines;
    }
}

#[test]
fn voice_header_and_terminator_must_be_complete() {
    let line = [
        0xf8, 0x13, 0, 0, 0, 0, 1, 0, 0, 0, 0x82, 0x60, 0xf8, 1, 0xff, 0xff,
    ];
    assert_eq!(body(&line), Some(&line[10..14]));
    assert_eq!(body(&line[1..]), None);
    for end in 0..line.len() {
        assert_eq!(body(&line[..end]), None);
    }
}
