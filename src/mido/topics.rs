//! What Mido can talk about, which the lower screen calls Details.
use super::*;

/// The topics that are open so far, by their numbers, and the cursor.
const LIST: u32 = 0x9468;
const COUNT: u32 = 0x9524;
/// Every topic has its number, the event it starts and its name.
const STRIDE: u32 = 64;
/// A bit for each that is not new any more, in the save.
const KNOWN: u32 = 0x1ec69;
/// As many rows as the lower screen has.
pub(crate) const ROWS: usize = 10;

fn name(m: &Memory, id: u16) -> Option<String> {
    let (base, count) = table(m, 36, 1, STRIDE)?;
    let at = (0..count.min(256)).map(|i| base + i * STRIDE);
    let record = at.into_iter().find(|&at| half(m, at) == Some(id))?;
    string(m, record + 8, STRIDE as usize - 8)
}

/// Where the cursor is: its row, the first one shown and how many there are.
fn cursor(m: &Memory, f: u32) -> Option<[usize; 3]> {
    let w = |i: u32| Some(m.plain_read32(f + COUNT + 4 * i)? as usize);
    let (total, row, start) = (w(0)?, w(1)?, w(2)?);
    let shown = total.min(ROWS);
    // The list has room for no more.
    (total <= 80 && row < shown && start + shown <= total).then_some([row, start, total])
}

impl Page {
    /// Whether these are the topics of Mido.
    pub(crate) fn topics(&self) -> bool {
        self.tag == "mido_topics"
    }

    /// The keys of what Mido says about one of them, below which the list
    /// stays as it is.
    pub(crate) fn speech(&self) -> Option<&[Action]> {
        let spoken = self.keys.iter().any(|k| k.1 == "Next");
        (self.topics() && spoken).then_some(&self.keys)
    }
}

pub(super) fn read(m: &Memory, f: u32, s: u32, root: u32) -> Option<Page> {
    let [row, start, total] = cursor(m, f)?;
    let ids: Vec<u16> = (start..start + total.min(ROWS))
        .map(|i| half(m, f + LIST + 2 * i as u32))
        .collect::<Option<_>>()?;
    let fresh = |id: u16| Some(byte(m, s + KNOWN + u32::from(id / 8))? >> (id % 8) & 1 == 0);
    let keys = match read_actions(m, true) {
        Some(View::Actions(keys)) => keys,
        _ => vec![],
    };
    let spoken = keys.iter().any(|k| k.1 == "Next");
    // Between two lines the keys of the list begin to come back. They only
    // stay once the speech is over, and come along as the list opens.
    let ready = byte(m, root + 0x10)? == 2;
    let opening = m.plain_read32(f + 0x3fc)? <= 12;
    Some(Page {
        tag: "mido_topics",
        phase: 3,
        heading: "Details".into(),
        row,
        start,
        total,
        rows: ids.iter().map(|&id| name(m, id)).collect::<Option<_>>()?,
        unregistered: ids.iter().map(|&id| fresh(id)).collect::<Option<_>>()?,
        help: [0x4d0, 0x510].map(|off| string(m, root + off, 64).unwrap_or_default()),
        keys: if spoken || ready || opening {
            keys
        } else {
            vec![]
        },
        ..Page::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use zakuro_core::memory::{MemoryRegion, MemoryState, Permission};
    use zakuro_core::services::hid::PadState as Pad;

    #[test]
    fn the_cursor_is_always_on_a_topic_that_shows() {
        const F: u32 = 0x08000000;
        let mut m = Memory::new(false, 0x0400_0000);
        let block = m.phys.allocate(MemoryRegion::Application, 0xa000).unwrap();
        m.map(F, block.addr, 0xa000, Permission::RW, MemoryState::Private);
        let mut read = |total: u32, row: u32, start: u32| {
            for (i, v) in [total, row, start].into_iter().enumerate() {
                m.write_bytes(F + COUNT + 4 * i as u32, &v.to_le_bytes());
            }
            cursor(&m, F)
        };
        assert_eq!(read(18, 2, 0), Some([2, 0, 18]));
        assert_eq!(read(18, 8, 8), Some([8, 8, 18]));
        assert_eq!(read(4, 3, 0), Some([3, 0, 4]));
        for [total, row, start] in [[0, 0, 0], [18, 10, 0], [18, 0, 9], [4, 4, 0], [81, 0, 0]] {
            assert_eq!(read(total, row, start), None, "{total} {row} {start}");
        }
    }

    #[test]
    fn only_the_topics_keep_their_list_during_a_speech() {
        let mut page = Page {
            tag: "mido_topics",
            keys: vec![Action(Pad::B, "Back"), Action(Pad::A, "OK")],
            ..Default::default()
        };
        assert!(page.speech().is_none());
        page.keys = vec![Action(Pad::X, "Fast-forward"), Action(Pad::A, "Next")];
        assert!(page.speech().is_some());
        page.tag = "mido";
        assert!(page.speech().is_none());
    }
}
