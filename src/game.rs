//! Read-only guest view. Never follow stale task pointers into MMIO.
use crate::battle::Battle;
use crate::pages::{self, Level, Slot};
use zakuro_core::memory::Memory;
#[derive(Clone, Debug, PartialEq, Default)]
pub enum ChoiceHelp {
    #[default]
    None,
    Facility([String; 2]),
    Restart([String; 2]),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum View {
    #[default]
    Hidden,
    FilePrompt(pages::FilePrompt),
    FileTransfer {
        saving: bool,
        step: u8,
    },
    Files {
        slots: Vec<Option<Slot>>,
        row: usize,
        saving: bool,
        empty: String,
    },
    Town(crate::town::Town),
    Terminal(crate::town::Terminal),
    Transit(String, Vec<Action>),
    Challenges(crate::quest::Challenges),
    Shop(crate::shop::Shop),
    Status(crate::status::Status),
    RosterExit {
        sheet: crate::status::Status,
        age: u8,
    },
    Book(crate::book::Book),
    Mido(crate::mido::Page),
    Scan(crate::mido::Scan),
    Camp(crate::camp::Camp),
    PlayLog(crate::play_log::PlayLog),
    Difficulty(crate::camp::Difficulty),
    Inventory(crate::camp::Inventory),
    Skills(crate::camp::Skills),
    Battle(Battle),
    Apps(pages::Apps),
    Lesson(pages::Lesson),
    SkillChange(crate::change::SkillChange),
    Level(Level),
    Allot(Level, Option<(Vec<String>, usize)>),
    AppAward(u32, Vec<Action>),
    ResultNext,
    Choice {
        /// On its way in, with no cursor yet.
        opening: bool,
        battle: bool,
        elevator: Option<String>,
        held: Option<Balance>,
        help: ChoiceHelp,
        keys: Vec<Action>,
        rows: Vec<String>,
        row: usize,
    },
    Engage(u32),
    Actions(Vec<Action>),
    Field(crate::chart::Chart, Vec<Action>),
    Title {
        rows: Vec<String>,
        row: usize,
        help: String,
        audio: bool,
        levels: Option<[u8; 3]>,
    },
    Name {
        keys: Vec<String>,
        row: usize,
        phase: u8,
    },
}
pub(crate) fn ptr(m: &Memory, addr: u32) -> Option<u32> {
    let p = m.plain_read32(addr)?;
    (p & 3 == 0
        && matches!(p,0x08000000..=0x0fffffff|0x14000000..=0x1fffffff|0x30000000..=0x3fffffff))
    .then_some(p)
}
pub(crate) fn bytes(m: &Memory, p: u32, n: usize) -> Option<Vec<u8>> {
    read_span(p, n, |addr| m.plain_read32(addr))
}

// plain_read32 accepts only a word in a single mapped page. Message
// lines can start two bytes before a boundary and end on either side.
fn read_span(p: u32, n: usize, read: impl Fn(u32) -> Option<u32>) -> Option<Vec<u8>> {
    let mut data = Vec::with_capacity(n);
    let mut addr = p & !3;
    let mut skip = (p & 3) as usize;
    while data.len() < n {
        let word = read(addr)?.to_le_bytes();
        let take = (n - data.len()).min(4 - skip);
        data.extend_from_slice(&word[skip..skip + take]);
        if data.len() == n {
            break;
        }
        addr = addr.checked_add(4)?;
        skip = 0;
    }
    Some(data)
}

#[test]
fn unaligned_strings_use_only_the_requested_pages() {
    let word = |addr| match addr {
        0xffc => Some(u32::from_le_bytes(*b"abcd")),
        0x1000 => Some(u32::from_le_bytes(*b"efgh")),
        _ => None,
    };
    assert_eq!(read_span(0xffe, 6, word).unwrap(), b"cdefgh");
    assert_eq!(read_span(0xfff, 3, word).unwrap(), b"def");
    assert_eq!(read_span(0x1002, 2, word).unwrap(), b"gh");
    assert_eq!(read_span(0x1002, 3, word), None);
    assert_eq!(read_span(0x1004, 0, word), Some(vec![]));
}
pub(crate) fn string(m: &Memory, p: u32, n: usize) -> Option<String> {
    let b = bytes(m, p, n)?;
    let b = b.split(|x| *x == 0).next()?;
    Some(decode_with(m, b))
}
pub(crate) fn decode_with(m: &Memory, b: &[u8]) -> String {
    let text = decode(b);
    if matches!(m.text_codec, zakuro_core::memory::TextCodec::ShiftJis) {
        text
    } else {
        text.chars().map(|c| m.text_codec.character(c)).collect()
    }
}
pub(crate) fn decode(b: &[u8]) -> String {
    let s = encoding_rs::SHIFT_JIS.decode_without_bom_handling(b).0;
    s.chars()
        .map(|c| match c {
            '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap(),
            '　' => ' ',
            _ => c,
        })
        .collect()
}
// The movie task is allocated before it starts and persists during shutdown.
// State 5 with the decoder open was observed in both the dream and rooftop films.
pub(crate) fn movie(m: &Memory) -> bool {
    m.plain_read32(0x44d048) == Some(1)
        && ptr(m, 0x44d04c).and_then(|t| m.plain_read32(t + 0x10)) == Some(5)
}
// The speaker window survives a held Hide text. Its phase alone cannot
// distinguish that from the same line being fully visible.
fn dialogue_window(m: &Memory) -> Option<(u8, bool)> {
    let w = ptr(m, 0x43e18c)?;
    let phase = m.plain_read32(w + 8)? as u8;
    let hidden = phase == 1 && m.plain_read32(w + 0x80)? & 0x0200_0000 != 0;
    Some((phase, hidden))
}

/// Whether the speech box is open, neither hidden nor on its way in or out,
/// and whether its line is over and no longer waits for Next.
pub(crate) fn speech(m: &Memory) -> Option<[bool; 2]> {
    let w = ptr(m, 0x43e18c)?;
    let phase = m.plain_read32(w + 8)? as u8;
    let hidden = m.plain_read32(w + 0x80)? & 0x0200_0000 != 0;
    let waits = m.plain_read32(w + 0x5c)? != 0;
    // The picture is a little behind, so it still counts in phase 3.
    let over = phase == 3 || phase == 4 && !waits;
    Some([matches!(phase, 1 | 4) && !hidden, over])
}

/// Whether there is no speech box at all.
pub(crate) fn unspoken(m: &Memory) -> bool {
    dialogue_window(m).is_none_or(|(phase, _)| phase == 0)
}

pub(crate) fn entry_prompt(m: &Memory) -> bool {
    dialogue_window(m) == Some((1, false))
}

pub(crate) fn dialogue_band_clear(m: &Memory, view: &View) -> bool {
    let keys = match view {
        View::Actions(keys) => keys,
        View::Mido(page) => match page.speech() {
            Some(keys) => keys,
            None => return false,
        },
        _ => return false,
    };
    if !keys.iter().any(|a| a.1 == "Next") || !keys.iter().any(|a| a.1 == "Hide text") || movie(m) {
        return false;
    }
    // Exclude transitions and choice prompts.
    matches!(dialogue_window(m), Some((0, _) | (1, true)))
}

fn title(m: &Memory) -> Option<View> {
    let p = ptr(m, 0x44e300)?;
    let table = ptr(m, 0x493bd0)?;
    if m.plain_read32(table)? != u32::from_le_bytes(*b"TBCR") || m.plain_read32(p)? >> 16 != 0x20 {
        return None;
    }
    let mode = m.plain_read32(p + 0x60)? & 0xffff;
    if !matches!(mode, 1 | 0x101) {
        return None;
    }
    let audio = mode == 0x101;
    let (count, stride, base) = if audio {
        (3, 150, table + 0x1a0)
    } else {
        (4, 86, table + 0x30)
    };
    if m.plain_read32(base - 16)? != u32::from_le_bytes(*b"TBL1")
        || m.plain_read32(base - 12)? != count * stride
    {
        return None;
    }
    let mut rows = Vec::new();
    let mut hints = Vec::new();
    for i in 0..count {
        let at = base + i * stride;
        rows.push(string(m, at, 22)?);
        hints.push(string(m, at + 22, (stride - 22) as usize)?);
    }
    let shown = string(m, ptr(m, 0x43da2c)? + 0x4d0, 128)?;
    let row = if audio {
        hints.iter().position(|h| *h == shown)?
    } else {
        m.plain_read32(p + 8)? as usize
    };
    let help = hints.get(row)?.clone();
    // The audio child owns its sliders independently from the title cursor.
    let levels = if audio {
        ptr(m, 0x44e2d0).and_then(|q| {
            let a = [
                m.plain_read32(q + 0x28)?,
                m.plain_read32(q + 0x2c)?,
                m.plain_read32(q + 0x30)?,
            ];
            a.iter().all(|n| *n <= 10).then(|| a.map(|n| n as u8))
        })
    } else {
        None
    };
    Some(View::Title {
        levels,
        rows,
        row,
        help,
        audio,
    })
}
// Read the keyboard signature from this guest, including after a restart
// or a scene restore. The USA update moved several read-only tables.
pub(crate) fn updated_tables(m: &Memory) -> bool {
    m.plain_read32(0x404fa8) == Some(0x82618260) && m.plain_read32(0x404fac) == Some(0x82638262)
}
fn name(m: &Memory) -> Option<View> {
    let p = ptr(m, 0x44d184)?;
    if m.plain_read32(p)? >> 16 != 0x20 {
        return None;
    }
    let phase = (m.plain_read32(p + 0x10)? >> 8) as u8;
    if !matches!(phase, 2 | 4) {
        return None;
    }
    let col = m.plain_read32(p + 0x20)? as usize;
    let y = m.plain_read32(p + 0x24)? as usize;
    if (y < 6 && col >= 15) || y > 6 {
        return None;
    }
    let mut keys = Vec::new();
    let keyboard = if updated_tables(m) {
        0x404fa8
    } else {
        0x405098
    };
    for pair in bytes(m, keyboard, 180)?.chunks_exact(2) {
        let code = u16::from_le_bytes(pair.try_into().unwrap());
        let chars = encoding_rs::SHIFT_JIS
            .decode_without_bom_handling(&[pair[1], pair[0]])
            .0
            .into_owned();
        let key = match code {
            0 | 0x8140 => String::new(),
            _ => chars
                .chars()
                .filter(|c| !c.is_control())
                .map(|c| match c {
                    '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap(),
                    '−' => '-',
                    '￥' => '\\',
                    _ => c,
                })
                .collect(),
        };
        keys.push(key);
    }
    keys.extend(["Space", "Back", "Next"].map(str::to_owned));
    let row = if y == 6 {
        90 + m.plain_read32(p + 0x63c)?.min(2) as usize
    } else {
        y * 15 + col
    };
    Some(View::Name { keys, row, phase })
}
fn journal_phase(m: &Memory) -> Option<u32> {
    m.plain_read32(ptr(m, 0x43dd50)? + 4)
}

fn file_transition(m: &Memory) -> bool {
    let Some(c) = ptr(m, 0x43da90) else {
        return false;
    };
    match (m.plain_read32(c + 0x18), m.plain_read32(c + 0x24)) {
        (Some(46 | 47), Some(6)) => matches!(
            ptr(m, 0x44de2c).and_then(|f| m.plain_read32(f + 8)),
            None | Some(0 | 1 | 3 | 4 | 16)
        ),
        (Some(5), Some(46 | 47)) | (Some(1 | 2), Some(5)) => true,
        _ => false,
    }
}

impl View {
    // X has many unrelated meanings. Only accelerate when the current
    // action strip offers FFWD, never while a choice owns that strip.
    pub fn fast_forward(&self, buttons: Pad) -> bool {
        let keys: &[Action] = match self {
            Self::Mido(page) => page.speech().unwrap_or_default(),
            Self::Actions(a) | Self::AppAward(_, a) | Self::Allot(Level { keys: a, .. }, None) => a,
            _ => return false,
        };
        keys.iter()
            .any(|Action(key, label)| *label == "Fast-forward" && buttons.contains(*key))
    }

    // Phase 21 invalidates the cursor before the lower display starts
    // moving. Keep the outgoing selection, help and vitals together.
    pub(crate) fn close_roster(&mut self) {
        *self = match std::mem::take(self) {
            Self::RosterExit { sheet, age } => Self::RosterExit {
                sheet,
                age: age.saturating_add(1),
            },
            Self::Status(mut sheet) if matches!(sheet.tag, "battle_revive" | "battle_swap") => {
                sheet.keys.clear();
                Self::RosterExit { sheet, age: 0 }
            }
            _ => Self::Hidden,
        };
    }

    pub fn refresh(&mut self, m: &Memory, file_menu: &mut Option<crate::camp::Camp>) {
        let returning = matches!(self, Self::Mido(v) if v.lobby().is_some());
        let mut next = Self::read_after(m, returning);
        let heading = crate::status::Status::heading_for(m);
        self.pair_recipients(&mut next, heading);
        self.keep_agreed(&mut next);
        // A tab stays as it was until the next one is in place. Note that one
        // too, for the way there.
        let before = self.tab().map(|_| self.clone());
        let to = next.tab().map(|_| Box::new(next.clone()));
        if !self.hold_tab(&next, heading) {
            self.accept(next, m, file_menu);
        }
        if let Some(before) = before {
            self.follow(m, heading, &before, to);
        }
    }

    /// A fusion can be agreed to from any of the demon's pages. The game then
    /// has the skills again for a moment, but never shows them.
    fn keep_agreed(&self, next: &mut Self) {
        let Self::Mido(page) = next else { return };
        if page.tag != "fusion_confirm" || page.phase != 33 {
            return;
        }
        page.agreed = match self {
            Self::Status(v) if matches!(v.content.tab(), Some((4 | 5, _))) => {
                Some(Box::new(v.clone()))
            }
            Self::Mido(v) => v.agreed.clone(),
            _ => None,
        };
    }

    /// Whom to use something on is a tab next to those of a demon. While one
    /// makes way for the other, both are pages of Status.
    fn pair_recipients(&mut self, next: &mut Self, tab: Option<(u8, bool)>) {
        use crate::status::Status;
        let Some((tab, changing)) = tab else { return };
        let cards = |c: &crate::camp::Camp| c.targeting() && c.stock.sort.is_none();
        match (&*self, &*next) {
            (Self::Camp(c), Self::Camp(n)) if tab != 0 && changing && cards(c) && cards(n) => {
                *self = Self::Status(Status::recipients(c));
            }
            (Self::Camp(c), Self::Status(_)) if tab != 0 && cards(c) => {
                *self = Self::Status(Status::recipients(c));
            }
            _ => (),
        }
        // The cursor is back later than the cards.
        let coming = tab != 0 || changing;
        if let (Self::Status(_), Self::Camp(n)) = (&*self, &*next) {
            if cards(n) && (coming || n.stock.phase == 0) {
                *next = Self::Status(Status {
                    tag: "status_transition",
                    keys: Vec::new(),
                    ..Status::recipients(n)
                });
            }
        }
    }

    fn accept(&mut self, mut next: Self, m: &Memory, file_menu: &mut Option<crate::camp::Camp>) {
        // The same phase comes back as something is used, and from one tab to
        // another. What is on show then stays.
        if matches!(&next, Self::Camp(c) if c.target_opening())
            && !matches!(self, Self::Inventory(_) | Self::Skills(_))
            && !matches!(self, Self::Camp(c) if c.target_opening())
        {
            next = Self::Hidden;
        }
        if let (Self::Scan(old), Self::Scan(new)) = (&*self, &mut next) {
            new.present_after(old);
        }
        // Slot previews temporarily replace the live party. Keep the original
        // Burroughs page until the slots open, then put it aside for Cancel.
        // A title-screen Load never has a Camp page to return to.
        if let Self::Camp(menu) = self {
            if menu.parent == "Burroughs" && menu.row < 2 {
                let opening = matches!(next, Self::Files { .. });
                if opening
                    || (matches!(next, Self::Actions(_) | Self::Hidden) && file_transition(m))
                {
                    menu.stock.phase = 0;
                    menu.keys.clear();
                    if !opening {
                        return;
                    }
                    if let Self::Camp(frozen) = std::mem::take(self) {
                        *file_menu = Some(frozen);
                    }
                }
            }
        } else if file_menu.is_some()
            && !matches!(
                next,
                Self::Files { .. } | Self::FilePrompt(_) | Self::FileTransfer { .. }
            )
        {
            if let Some(menu) = file_menu.take() {
                if matches!(next, Self::Actions(_) | Self::Hidden) && file_transition(m) {
                    *self = Self::Camp(menu);
                    return;
                }
            }
        }
        // Count the ticks of a page on its way out.
        if let (Self::Book(old), Self::Book(page)) = (&*self, &mut next) {
            if page.away.is_some() {
                page.away = Some(old.away.map_or(0, |age| age.saturating_add(1)));
            }
        }
        // A committed placement drops its cursor immediately. Carry only
        // its visual selection onto the sliding sheet, never its controls.
        if let Self::RosterExit { sheet, .. } = &mut next {
            if let Self::Status(old) | Self::RosterExit { sheet: old, .. } = &*self {
                use crate::status::Content::Roster;
                if let (Roster { grid: source, .. }, Roster { grid, .. }) =
                    (&old.content, &mut sheet.content)
                {
                    grid.selected = source.selected;
                }
            }
        }
        // G is released one display tick before its last quarter clears.
        // Never postpone a live command or a cancel back into a list.
        if let (Self::RosterExit { age, .. }, Self::Battle(b)) = (&mut *self, &next) {
            if *age == 9 && b.commands.is_empty() && b.keys.is_empty() && !b.auto {
                *age += 1;
                return;
            }
        }
        // Swap slides the whole top screen in and out. Repartitioning it
        // mid-slide would split the arena and leave disconnected stat rows.
        // Returning from a detail tab reuses phase 0, but the portrait
        // stays put. Keep that sheet read-only until its roster is ready.
        if let Self::Status(page) = &mut next {
            match page.tag {
                "swap_close" => {
                    self.close_roster();
                    return;
                }
                "swap_open" => {
                    if !matches!(self, Self::Status(_)) {
                        *self = Self::Hidden;
                        return;
                    }
                    page.tag = "status_transition";
                }
                _ => (),
            }
        }
        if let (Self::Mido(previous), Self::Mido(incoming)) = (&*self, &mut next) {
            incoming.advance_reveal(previous);
        }
        // The brief to Mido still shows the proposed skills. Keep them
        // above the dialogue until the actual fusion sequence starts.
        if let Self::Mido(page) = self {
            if matches!(page.tag, "fusion_confirm" | "fusion_pledge")
                && matches!(next, Self::Actions(_) | Self::Hidden)
                && page.hold_pledge(m)
            {
                page.keys = match next {
                    Self::Actions(keys) => keys,
                    _ => Vec::new(),
                };
                return;
            }
        }
        // After the final spoken line a disabled skill strip can briefly
        // return before results. Wait for a live turn before restoring HUD.
        if matches!(self, Self::Actions(_) | Self::Choice { .. })
            && matches!(&next, Self::Battle(b) if matches!(b.mode,29|39) && !b.auto)
            && ptr(m, 0x43da2c).and_then(|p| pages::byte(m, p + 0x10)) == Some(1)
        {
            *self = Self::Actions(Vec::new());
            return;
        }
        // The outgoing menu stops owning input before H publishes its tab.
        // Keep its artwork in place, with neither keys nor selectable rows.
        if matches!(&next, Self::Hidden | Self::Actions(_))
            || matches!(&next, Self::Status(v) if v.tag == "status_transition")
        {
            // G slides a page for about 20 ticks or deactivates its
            // cursor for two ticks between rows. Preserve the outgoing
            // sheet without clicks until the destination is published.
            let roster = match &mut *self {
                Self::Status(crate::status::Status {
                    content: crate::status::Content::Roster { grid, .. },
                    keys,
                    ..
                }) => Some((grid, keys)),
                Self::Camp(c) => Some((&mut c.stock, &mut c.keys)),
                _ => None,
            };
            if let Some((grid, keys)) = roster {
                if matches!(grid.phase, 3 | 6 | 8)
                    && ptr(m, 0x43dcf0).is_some_and(|g| {
                        let cursor = match (m.plain_read32(g + 0x1c), grid.compact) {
                            (Some(3), false) => return grid.capacity > 12,
                            (Some(8), false) => 0xa08,
                            (Some(8), true) => 0xa6c,
                            (Some(6), false) => 0x940,
                            (Some(6), true) => 0x9a4,
                            _ => return false,
                        };
                        m.plain_read32(g + cursor) == Some(6)
                    })
                {
                    grid.phase = 3;
                    keys.clear();
                    return;
                }
            }
            // During a return from a field cast, the guest closes the
            // button strip before handing the cursor back to the parent.
            // Keep the outgoing page read-only while the templates change.
            if let Some(c) = ptr(m, 0x43da90) {
                match (
                    &mut *self,
                    m.plain_read32(c + 0x18),
                    m.plain_read32(c + 0x24),
                ) {
                    (Self::Mido(page), Some(7), Some(6)) if page.tag == "fusion_recommended" => {
                        page.phase = 31;
                        page.keys.clear();
                        return;
                    }
                    (Self::Status(page), Some(8 | 9), Some(7 | 8))
                        if ptr(m, 0x43dd68).and_then(|f| m.plain_read32(f + 0x400)) == Some(2) =>
                    {
                        page.tag = "status_transition";
                        page.keys.clear();
                        return;
                    }
                    // The guest removes its command strip before the next
                    // sheet opens. Retire input immediately but keep the
                    // selected command and roster over the empty grid.
                    (Self::Camp(v), Some(3 | 4 | 18 | 22 | 23 | 34), Some(6))
                    | (Self::Camp(v), Some(2), Some(3)) => {
                        v.stock.phase = 0;
                        v.keys.clear();
                        return;
                    }
                    // Camp closes G before the journal publishes rows.
                    // On B the journal exits through 3, then 0, before
                    // Camp reclaims the strip. A tavern has no such parent.
                    (Self::Camp(v), Some(35 | 36), Some(6))
                        if v.parent == "Quest" && matches!(journal_phase(m), Some(0 | 1)) =>
                    {
                        v.stock.phase = 0;
                        v.keys.clear();
                        return;
                    }
                    (Self::Challenges(v), Some(35 | 36), Some(6))
                        if matches!(journal_phase(m), Some(0 | 3)) =>
                    {
                        v.switching = true;
                        v.keys.clear();
                        return;
                    }
                    (Self::Challenges(v), Some(5), Some(35 | 36))
                    | (Self::Challenges(v), Some(1 | 2), Some(5))
                        if v.switching =>
                    {
                        return
                    }
                    (Self::Camp(v), Some(27), Some(3)) | (Self::Camp(v), Some(28), Some(27))
                        if v.labels.get(v.row).is_some_and(|s| s == "Mido") =>
                    {
                        v.stock.phase = 0;
                        v.keys.clear();
                        return;
                    }
                    // The new controller still publishes the old Camp keys
                    // for several ticks over black before its dialogue.
                    (_, Some(2 | 6), Some(28)) if matches!(&next, Self::Actions(keys) if keys.iter().any(|a| a.1 == "Zoom in" || a.1 == "Zoom out")) =>
                    {
                        next = Self::Hidden;
                    }
                    // Keep the selection visible through item use and tab
                    // handoff, with no lingering mouse or shoulder actions.
                    (Self::Camp(v), Some(4), Some(11)) | (Self::Camp(v), Some(10 | 11), _)
                        if v.parent == "Use item" =>
                    {
                        v.keys.clear();
                        return;
                    }
                    // All three inventory tabs pass through 5 on exit
                    // and 40 before a Sort window acquires its cursor.
                    (Self::Inventory(v), Some(5 | 40), Some(10 | 12 | 13))
                    | (Self::Inventory(v), Some(1 | 2 | 11), Some(5))
                        if v.sort.is_none() =>
                    {
                        v.keys.clear();
                        return;
                    }
                    // So do the apps and the play log, and without them the
                    // scene would show for a moment.
                    (Self::Apps(v), Some(1 | 2 | 5), Some(34 | 5)) => {
                        v.mode = 7;
                        return;
                    }
                    (Self::PlayLog(v), Some(1 | 2 | 5), Some(44 | 5)) => {
                        v.keys.clear();
                        return;
                    }
                    (Self::Difficulty(v), Some(1 | 2 | 5), Some(43 | 5)) => {
                        v.keys.clear();
                        return;
                    }
                    (Self::Status(v), Some(11 | 15 | 24 | 25), _)
                    | (Self::Status(v), Some(2), Some(24 | 25)) => {
                        v.tag = "status_transition";
                        v.keys.clear();
                        return;
                    }
                    (Self::Skills(v), Some(40 | 41), Some(14 | 21))
                    | (Self::Skills(v), Some(15), Some(5))
                        if v.sort.is_none() =>
                    {
                        v.keys.clear();
                        return;
                    }
                    (Self::Camp(v), Some(4), Some(15)) | (Self::Camp(v), Some(15), Some(5))
                        if v.parent == "Use skill" =>
                    {
                        v.keys.clear();
                        return;
                    }
                    (Self::Skills(v), Some(5), Some(14))
                    | (Self::Skills(v), Some(1..=3 | 6), Some(5)) => {
                        v.keys.clear();
                        return;
                    }
                    _ => (),
                }
            }
            match self {
                Self::Mido(page) if page.hold_sheet(m) => {
                    page.phase = 31;
                    page.keys.clear();
                    return;
                }
                Self::Book(page) if matches!(&next, Self::Status(_)) => {
                    page.tag = "book_return";
                    page.keys.clear();
                    return;
                }
                Self::Status(sheet) if matches!(&next, Self::Status(_)) => {
                    sheet.tag = "status_transition";
                    sheet.keys.clear();
                    return;
                }
                _ => (),
            }
        }
        // The grid relinquishes its rows before the incoming status tab
        // publishes them. Keep the last valid sheet without its controls.
        if let (Self::Status(sheet), Self::Hidden | Self::Actions(_) | Self::Status(_)) =
            (&mut *self, &next)
        {
            if (ptr(m, 0x43da90).and_then(|c| m.plain_read32(c + 0x18)) == Some(20)
                || ptr(m, 0x439ca8).and_then(|b| m.plain_read32(b + 0x54a8)) == Some(27))
                && (matches!(&next,Self::Status(v) if v.tag=="status_transition")
                    || matches!(
                        ptr(m, 0x43dcf0).and_then(|g| m.plain_read32(g + 0x1c)),
                        Some(0 | 21)
                    ))
            {
                sheet.tag = "status_transition";
                sheet.keys.clear();
                return;
            }
        }
        *self = next;
    }
    pub fn read(m: &Memory) -> Self {
        Self::read_after(m, false)
    }
    fn read_after(m: &Memory, returning: bool) -> Self {
        engage(m)
            .or_else(|| crate::shop::Shop::read(m).map(Self::Shop))
            .or_else(|| crate::book::Book::read(m).map(Self::Book))
            .or_else(|| crate::change::SkillChange::read(m))
            .or_else(|| pages::apps(m))
            .or_else(|| pages::lesson(m))
            .or_else(|| crate::status::Status::dismiss(m).map(Self::Status))
            .or_else(|| pages::files(m))
            .or_else(|| pages::level(m))
            .or_else(|| {
                let view = coming_choices(m)?;
                let early = matches!(
                    view,
                    View::Choice {
                        opening: true,
                        battle: true,
                        ..
                    }
                );
                (!early).then_some(view)
            })
            .or_else(|| crate::mido::Scan::read(m).map(Self::Scan))
            .or_else(|| crate::status::Status::recommended_tab(m).map(Self::Status))
            .or_else(|| crate::mido::Page::read(m, returning).map(Self::Mido))
            .or_else(|| {
                let sheet = crate::status::Status::read(m)?;
                if sheet.summoning() {
                    // Advance by guest time even when the renderer skips a
                    // frame or starts in the middle of the exit.
                    let tick = m.plain_read32(ptr(m, 0x43dcf0)? + 0x18)?;
                    Some(Self::RosterExit {
                        sheet,
                        age: tick.saturating_sub(1) as u8 * 2,
                    })
                } else {
                    Some(Self::Status(sheet))
                }
            })
            .or_else(|| crate::play_log::PlayLog::read(m))
            .or_else(|| crate::camp::Difficulty::read(m))
            .or_else(|| crate::camp::Camp::read(m))
            .or_else(|| Battle::read(m))
            .or_else(|| title(m))
            .or_else(|| name(m))
            .or_else(|| crate::quest::Challenges::read(m).map(Self::Challenges))
            .or_else(|| crate::town::Terminal::read(m))
            .or_else(|| crate::town::Town::read(m).map(Self::Town))
            .or_else(|| {
                // The outgoing camp strip survives two ticks before the
                // journal starts sliding. Tavern has no camp task and can
                // still own the live Quest key during phase zero.
                let view = actions(m)?;
                // Register All can leave the old strip live after the book
                // task releases its rows. Only Book may own these actions.
                if matches!(&view, View::Actions(keys) if keys.iter().any(|k| k.1=="Reg. All")) {
                    return None;
                }
                if let Self::Actions(keys) = &view {
                    let opening = match journal_phase(m) {
                        Some(0) => matches!(
                            ptr(m, 0x43da90).and_then(|c| m.plain_read32(c + 0x18)),
                            Some(35 | 36)
                        ),
                        Some(1) => true,
                        _ => false,
                    };
                    if opening
                        && keys
                            .iter()
                            .any(|a| matches!(a.1, "Quest" | "Zoom in" | "Zoom out"))
                    {
                        return None;
                    }
                }
                Some(view)
            })
            .unwrap_or_default()
    }
    pub fn tag(&self) -> (&'static str, usize) {
        match self {
            Self::FileTransfer { saving, step } => {
                (if *saving { "saving" } else { "loading" }, *step as usize)
            }
            Self::FilePrompt(v) => match &v.answers {
                Some((_, row)) => ("file_confirm", *row),
                None => ("file_message", v.slot),
            },
            Self::Files { row, saving, .. } => (if *saving { "save" } else { "load" }, *row),
            Self::Transit(..) => ("transit", 0),
            Self::Terminal(t) => ("terminal", t.first + t.row),
            Self::Town(t) => ("town", t.row),
            Self::Challenges(q) => match q.sort {
                Some(i) => ("quest_sort", i),
                None => (
                    if q.main { "main_quests" } else { "challenges" },
                    q.start + q.row,
                ),
            },
            Self::Status(v) => (v.tag, v.row),
            Self::RosterExit { age, .. } => ("roster_exit", usize::from(*age)),
            Self::Shop(v) => (v.tag, v.cursor()),
            Self::Book(v) => (
                v.tag,
                if v.menu.is_empty() {
                    v.start + v.row
                } else {
                    v.focus
                },
            ),
            Self::Mido(v) => (v.tag, v.row),
            Self::Scan(v) => (
                if v.display.error() {
                    "fusion_error"
                } else if v.display.done {
                    "fusion_complete"
                } else {
                    "fusing"
                },
                v.display.count(),
            ),
            Self::Camp(c) => c.tag(),
            Self::PlayLog(v) => ("play_log", v.first),
            Self::Difficulty(v) => ("difficulty", v.row),
            Self::Skills(v) => match v.sort {
                Some(i) => ("skill_sort", i),
                None if v.have => ("camp_have", v.row),
                None => ("camp_skills", v.start + v.row),
            },
            Self::Inventory(c) => match c.sort {
                Some(i) => ("inventory_sort", i),
                None => (
                    match c.title {
                        "Key Items" => "key_items",
                        "Relics" => "relics",
                        _ => "inventory",
                    },
                    c.start + c.row,
                ),
            },
            Self::Level(v) => ("level", v.row),
            Self::Allot(_, Some((_, row))) => ("allot_confirm", *row),
            Self::Allot(_, None) => ("allot_message", 0),
            Self::AppAward(points, _) => ("app_award", *points as usize),
            Self::Battle(v) => v.tag(),
            Self::SkillChange(v) => v.tag(),
            Self::Lesson(v) => match (v.stage, v.phase, &v.answers) {
                (_, _, Some((_, row))) => ("learn_choice", *row),
                (17, 2, _) => ("whisper", v.source),
                (17, 3, _) => ("replace", v.dest),
                (17, 10, _) => ("learn_boost", v.dest),
                (17, 4 | 5, _) => ("staging", v.dest),
                (17, 99..=101, _) => ("learn_confirm", v.dest),
                (17, _, _) => ("learn_intro", 0),
                (11, _, _) => ("demon_level", v.source),
                (13, 4, _) => ("learn_inspect", v.source),
                _ => ("learn", v.source),
            },
            Self::Apps(pages::Apps {
                confirm: Some((_, row)),
                ..
            }) => ("app_confirm", *row),
            Self::Apps(v) => match v.sort {
                Some(row) => ("app_sort", row),
                None => (
                    match v.mode {
                        3 => "apps",
                        5 => "app_purchase",
                        _ => "app_wait",
                    },
                    v.start as usize + v.row,
                ),
            },
            Self::ResultNext => ("results", 0),
            Self::Choice { row, .. } => ("choice", *row),
            Self::Engage(p) => ("engage", *p as usize),
            Self::Field(c, _) => (if c.open { "mapper" } else { "field" }, c.category as usize),
            Self::Actions(a) => ("actions", a.len()),
            Self::Hidden => ("hidden", 0),
            Self::Title { row, audio, .. } => (if *audio { "audio" } else { "title" }, *row),
            Self::Name { row, phase, .. } => {
                (if *phase == 2 { "name" } else { "name_prompt" }, *row)
            }
        }
    }
}
use zakuro_core::services::hid::PadState as Pad;
#[derive(Clone, Debug, PartialEq)]
pub struct Action(pub Pad, pub &'static str);
fn engage(m: &Memory) -> Option<View> {
    let p = ptr(m, 0x43dc28)?;
    let phase = m.plain_read32(p + 4)?;
    (1..=5).contains(&phase).then_some(View::Engage(phase))
}
pub(crate) fn actions(m: &Memory) -> Option<View> {
    read_actions(m, false)
}
// Looking up or down replaces the field strip with just Back and OK.
// Those keys alone also occur in menus. Require live, matching player
// and automap controllers before keeping the map through the transition.
fn field_camera(m: &Memory, strip: &[u8], changing: bool) -> Option<View> {
    const EMPTY: u32 = 0x510012;
    let slots: [u32; 6] =
        std::array::from_fn(|i| u32::from_le_bytes(strip[4 * i..4 * i + 4].try_into().unwrap()));
    let inspecting = slots == [EMPTY, EMPTY, EMPTY, EMPTY, 0x20002, 0x10001];
    if !inspecting && !(changing && slots == [EMPTY, EMPTY, 0x1e0004, 0x490003, 0x510002, 0x10001])
    {
        return None;
    }
    let player = ptr(m, 0x447600)?;
    let chart = ptr(m, 0x44cdf0)?;
    if ptr(m, 0x43da90).is_some()
        || m.plain_read32(player + 4)? != 8
        || m.plain_read32(player + 12)? != m.plain_read32(chart + 12)?
        || m.plain_read32(player + 16)? != m.plain_read32(chart + 16)?
    {
        return None;
    }
    let keys = if changing {
        Vec::new()
    } else {
        vec![Action(Pad::B, "Back"), Action(Pad::A, "OK")]
    };
    Some(View::Field(crate::chart::Chart::read(m)?, keys))
}

// Changing the quest can reconfigure Brief while the list remains active.
pub(crate) fn read_actions(m: &Memory, changing: bool) -> Option<View> {
    let root = ptr(m, 0x43da2c)?;
    let phase = m.plain_read32(root + 0x10)? & 255;
    if !matches!(phase, 1 | 2) {
        return None;
    }
    let b = bytes(m, root + 0x494, 60)?;
    if b[48] == 1 && !changing && (phase == 1 || b[16..20] == [2, 0, 2, 0]) {
        if let Some(view) = field_camera(m, &b, phase == 1) {
            return Some(view);
        }
    }
    // The Tavern owns its keys during the first four ticks of entry.
    if b[48] != 1
        || (phase == 1 && !changing && b[8..12] != [4, 0, 0x50, 0] && b[12..16] != [3, 0, 0x24, 0])
    {
        return None;
    }
    let mut commands = Vec::new();
    for slot in b[..24].chunks_exact(4) {
        let action = match slot {
            [18, 0, 0x51 | 0, 0] => continue,
            [0, 0, 0, 0] if b[..4] == [8, 0, 0x2d, 0] => continue,
            [1, 0, 0x14, 0] => Action(Pad::A, "Summon"),
            [4, 0, 0x40, 0] => Action(Pad::Y, "Old"),
            [4, 0, 0x41, 0] => Action(Pad::Y, "New"),
            [3, 0, 0x23, 0] => Action(Pad::X, "Reg. All"),
            // The wide Change Skill key takes the adjacent strip slot too.
            [9, 0, 0x44, 0] => Action(Pad::X, "Change Skill"),
            [0, 0, 0, 0] if b[8..12] == [9, 0, 0x44, 0] => continue,
            [3, 0, 0x24, 0] => Action(Pad::X, "Skip"),
            [8, 0, 0x2d, 0] => Action(Pad::Y, "Run Search"),
            [3, 0, 0x43, 0] => Action(Pad::X, "Equal"),
            [2, 0, 0x27, 0] => Action(Pad::B, "Reset"),
            [1, 0, 0x47, 0] => Action(Pad::A, "Allot"),
            [3, 0, 0x27, 0] => Action(Pad::X, "Reset"),
            [4, 0, 0x28, 0] => Action(Pad::Y, "Switch"),
            [3, 0, 0x2a, 0] => Action(Pad::X, "Recs."),
            [6, 0, 0x18, 0] => Action(Pad::R, "History"),
            [1, 0, 0x2b, 0] => Action(Pad::A, "Fusion"),
            [4, 0, 8, 0] => Action(Pad::Y, "Zoom in"),
            [4, 0, 0x50, 0] => Action(Pad::Y, "Quest"),
            [5, 0, 0x45, 0] => Action(Pad::L, "Have"),
            [6, 0, 0x45, 0] => Action(Pad::R, "Have"),
            [5, 0, 0x1c, 0] => Action(Pad::L, "All"),
            [6, 0, 0x1c, 0] => Action(Pad::R, "All"),
            [5, 0, 0x2e, 0] => Action(Pad::L, "Info"),
            [6, 0, 0x2e, 0] => Action(Pad::R, "Info"),
            [5, 0, 0x2f, 0] => Action(Pad::L, "Note"),
            [6, 0, 0x2f, 0] => Action(Pad::R, "Note"),
            [5, 0, 0x30, 0] => Action(Pad::L, "Brief"),
            [6, 0, 0x30, 0] => Action(Pad::R, "Brief"),
            [1, 0, 0x32, 0] => Action(Pad::A, "Give"),
            [1, 0, 0x35, 0] => Action(Pad::A, "Settle"),
            [pad @ (5 | 6), 0, code @ (0x36..=0x39 | 0x0c..=0x12), 0] => {
                let key = if *pad == 5 { Pad::L } else { Pad::R };
                let label = if *code >= 0x36 {
                    ["All", "Weapon", "Armor", "Items"][usize::from(*code - 0x36)]
                } else {
                    ["Sword", "Gun", "Bullet", "Head", "Body", "Legs", "Acc."]
                        [usize::from(*code - 0x0c)]
                };
                Action(key, label)
            }
            [4, 0, 0x13, 0] => Action(Pad::Y, "Current"),
            [1, 0, 0x31, 0] => Action(Pad::A, "Take"),
            [1, 0, 0x33, 0] => Action(Pad::A, "Abandon"),
            [4, 0, 0x33, 0] => Action(Pad::Y, "Abandon"),
            [4, 0, 7, 0] => Action(Pad::Y, "Zoom out"),
            [3, 0, 11, 0] => Action(Pad::X, "Sort"),
            [5, 0, 0x16, 0] => Action(Pad::L, "Equip"),
            [6, 0, 0x16, 0] => Action(Pad::R, "Equip"),
            [5, 0, 0x15, 0] => Action(Pad::L, "Skill"),
            [6, 0, 0x19, 0] => Action(Pad::R, "Profile"),
            [5, 0, 0x18, 0] => Action(Pad::L, "History"),
            [1, 0, 0x48, 0] => Action(Pad::A, "Stock"),
            [5, 0, 25, 0] => Action(Pad::L, "Profile"),
            [6, 0, 21, 0] => Action(Pad::R, "Skill"),
            [6, 0, 5, 0] => Action(Pad::R, "Auto"),
            [4, 0, 4, 0] => Action(Pad::Y, "Analyze"),
            [3, 0, 3, 0] => Action(Pad::X, "Effects"),
            [5, 0, 5, 0] => Action(Pad::L, "Auto"),
            [6, 0, 0x3b, 0] => Action(Pad::R, "Hide text"),
            [3, 0, 0x42, 0] => Action(Pad::X, "Fast-forward"),
            [1, 0, 0x25, 0] => Action(Pad::A, "Next"),
            [4, 0, 0x29, 0] => Action(Pad::Y, "End"),
            [4, 0, 0x1e, 0] => Action(Pad::Y, "Menu"),
            // Exit lingers after the terminal grid stops accepting input.
            [2, 0, 0x46, 0] if changing => Action(Pad::B, "Exit"),
            [2, 0, 2, 0] => Action(Pad::B, "Back"),
            [2, 0, 0x25, 0] => Action(Pad::B, "Next"),
            [3, 0, 0x49, 0] => Action(Pad::X, "Attack"),
            [2, 0, 0x51, 0] => Action(Pad::B, "Camera"),
            [4, 0, 0x2c, 0] => Action(Pad::Y, "Cancel"),
            [2, 0, 0x2c, 0] => Action(Pad::B, "Cancel"),
            [1, 0, 1, 0] => Action(Pad::A, "OK"),
            _ => return None,
        };
        commands.push(action)
    }
    if ptr(m, 0x44dc20).is_some() && commands == [Action(Pad::A, "Next")] {
        return Some(View::ResultNext);
    }
    if commands.contains(&Action(Pad::B, "Camera")) && commands.contains(&Action(Pad::A, "OK")) {
        if let Some(c) = crate::chart::Chart::read(m) {
            return Some(View::Field(c, commands));
        }
    }
    (!commands.is_empty()).then_some(View::Actions(commands))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Balance {
    // IV draws the quote directly over the scene in facilities.
    OnScene,
    Macca {
        amount: u32,
        change: i32,
    },
    Coins(u16),
    Item {
        name: String,
        icon: Option<u16>,
        count: u32,
    },
}
// USA 0x310860 opens the coin panel with this sequence of the answer
// window's animation table. 0x317ba8 closes it with the next, 0x404098.
const COINS_OPEN: u32 = 0x404060;

impl Balance {
    fn read(m: &Memory, w: u32) -> Option<Self> {
        // The same answer window is reused by deliveries, negotiation and
        // Charon. Amounts and item IDs survive after their panels close.
        // Each panel enters phase 1 before reaching its steady phase 2.
        // The coin panel returns to phase 2 after closing too, and W+8C
        // stays set from its first use. Only its animation tells them apart.
        if matches!(pages::byte(m, w + 0x88)?, 1 | 2)
            && m.plain_read32(w + 0x8c)? == 1
            && m.plain_read32(w + 0x984 + 0x78)?
                == if updated_tables(m) {
                    0x403fb8
                } else {
                    COINS_OPEN
                }
        {
            return Some(Self::Coins(pages::half(m, w + 0x90)?));
        }
        let [phase, money, item, _] = m.plain_read32(w + 0x7c)?.to_le_bytes();
        if !matches!(phase, 1 | 2) {
            return None;
        }
        let count = m.plain_read32(w + 0x6c)?;
        match (money, item) {
            // The facility keeps the balance on the upper screen before
            // and after charging. W+64 is the payment animation counter.
            (1, 0) if pages::byte(m, w + 0x2f)? == 1 => Some(Self::OnScene),
            (1, 0) => Some(Self::Macca {
                amount: count,
                change: if pages::byte(m, w + 0x80)? == 1 {
                    m.plain_read32(w + 0x70)? as i32
                } else {
                    0
                },
            }),
            (0, 1) => {
                let id = m.plain_read32(w + 0x68)?;
                let (at, icon) = match id {
                    1..=60 => {
                        let (base, n) = pages::table(m, 8, 1, 128)?;
                        let record = base + (id - 1) * 128;
                        if id > n || u32::from(pages::half(m, record + 96)?) != id {
                            return None;
                        }
                        (record, pages::byte(m, record + 108).map(u16::from))
                    }
                    831..=950 => {
                        let (base, n) = pages::table(m, 8, 0, 88)?;
                        let record = (0..n.min(120))
                            .map(|i| base + i * 88)
                            .find(|&at| pages::half(m, at + 80) == Some(id as u16))?;
                        (record, None)
                    }
                    _ => return None,
                };
                Some(Self::Item {
                    name: string(m, at, 32)?,
                    icon,
                    count,
                })
            }
            _ => None,
        }
    }
}

// clearSaveProc uses the ordinary answer cursor. The inheritance
// description follows its row in clearSave.tbb, independently of R.
fn restart_help(m: &Memory, row: u32) -> Option<ChoiceHelp> {
    let controller = ptr(m, 0x43de80)?;
    if m.plain_read32(controller + 0xc)? != 8 {
        return None;
    }
    let (table, n) = pages::table(m, 60, 0, 82)?;
    if row >= n {
        return None;
    }
    let text = string(m, table + row * 82, 82)?;
    let mut lines = text.lines();
    Some(ChoiceHelp::Restart([
        lines.next()?.into(),
        lines.next().unwrap_or_default().into(),
    ]))
}

pub(crate) fn choices(m: &Memory) -> Option<View> {
    answers(m, false)
}

/// The same, and from when it begins to come in on the lower screen.
pub(crate) fn coming_choices(m: &Memory) -> Option<View> {
    choices(m).or_else(|| {
        // It has its answers while the message still waits for Next. Their own
        // keys only begin to come up once it moves.
        let up = pages::byte(m, ptr(m, 0x43da2c)? + 0x10)? == 1
            && matches!(read_actions(m, true), Some(View::Actions(keys)) if keys.iter().any(|a| a.1 == "OK"));
        up.then(|| answers(m, true)).flatten()
    })
}

/// The same for a page whose own keys tell nothing: from when the box has
/// moved on from where it waits, one screen to the right.
pub(crate) fn sliding_choices(m: &Memory) -> Option<View> {
    const AWAY: u32 = 320 << 12;
    choices(m).or_else(|| {
        let left = m.plain_read32(ptr(m, 0x43e190)? + 0xd0)?;
        (1..AWAY)
            .contains(&left)
            .then(|| answers(m, true))
            .flatten()
    })
}

fn answers(m: &Memory, opening: bool) -> Option<View> {
    let window = ptr(m, 0x43e190)?;
    let state = m.plain_read32(window + 8)? & 0xffff;
    if state != if opening { 0x0b02 } else { 0x0b01 } {
        return None;
    }
    let row = m.plain_read32(window + 0x18)? as usize;
    let count = m.plain_read32(window + 0x20)? as usize;
    if !(1..=12).contains(&count) || row >= count {
        return None;
    }
    let desc = ptr(m, window + 4)?;
    let chars = ptr(m, desc)?;
    let len = m.plain_read32(desc + 8)?;
    if !(1..=2048).contains(&len) {
        return None;
    }
    let rows = decoded_answers(
        |b| decode_with(m, b),
        count,
        (0..len).map(|i| m.plain_read32(chars + i * 32).map(|a| a as u16)),
    )?;
    let keys = match actions(m) {
        Some(View::Actions(keys)) => keys,
        _ => Vec::new(),
    };
    let mut help = Default::default();
    let mut held = Balance::read(m, window);
    if keys.contains(&Action(Pad::Y, "Quest")) {
        // Moving off Heal hides the price. Keep the same list origin
        // and pointer targets throughout this facility menu.
        if held.is_none() && pages::byte(m, window + 0x2f) == Some(1) {
            held = Some(Balance::OnScene);
        }
        if let Some(p) = ptr(m, 0x43da2c) {
            help = ChoiceHelp::Facility(
                [0x4d0, 0x510].map(|o| string(m, p + o, 64).unwrap_or_default()),
            );
        }
    } else if count == 3 {
        help = restart_help(m, row as u32).unwrap_or_default();
    }
    let battle = ptr(m, 0x439ca8).is_some();
    let elevator = if !battle && held.is_none() && elevator_choices(&rows) {
        // The mapper still shows the departure floor behind the choices.
        // Destination floors need not be contiguous or in numeric order.
        ptr(m, 0x44cdf0)
            .and_then(|p| string(m, p + 0x122a8, 96))
            .filter(|s| !s.is_empty())
    } else {
        None
    };
    Some(View::Choice {
        opening,
        battle,
        elevator,
        held,
        rows,
        row,
        keys,
        help,
    })
}

fn elevator_choices(rows: &[String]) -> bool {
    let Some((cancel, floors)) = rows.split_last() else {
        return false;
    };
    cancel == "Cancel"
        && !floors.is_empty()
        && floors.iter().all(|floor| {
            let label = floor.strip_prefix('B').unwrap_or(floor);
            label
                .strip_suffix('F')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
}

#[test]
fn elevator_uses_the_live_list_including_basements_and_skipped_floors() {
    assert!(elevator_choices(&["54F".into(), "Cancel".into()]));
    assert!(elevator_choices(&[
        "B8F".into(),
        "B9F".into(),
        "Cancel".into()
    ]));
    assert!(elevator_choices(&[
        "43F".into(),
        "1F".into(),
        "B2F".into(),
        "Cancel".into()
    ]));
    assert!(!elevator_choices(&["Cancel".into()]));
    assert!(!elevator_choices(&[
        "Take the tunnel".into(),
        "Cancel".into()
    ]));
    assert!(!elevator_choices(&["54F".into(), "No".into()]));
}

#[cfg(test)]
fn answer_lines(count: usize, codes: impl Iterator<Item = Option<u16>>) -> Option<Vec<String>> {
    decoded_answers(decode, count, codes)
}
fn decoded_answers(
    decode: impl Fn(&[u8]) -> String,
    count: usize,
    codes: impl Iterator<Item = Option<u16>>,
) -> Option<Vec<String>> {
    let mut lines = vec![Vec::new(); count];
    let mut n = 0;
    let mut speaker = false;
    for (i, code) in codes.enumerate() {
        let code = code?;
        // Negotiations may prefix the first answer with a terminated
        // speaker name. It belongs to the caption, never to an answer.
        if i == 0 && code == 0xf812 {
            speaker = true;
            continue;
        }
        if speaker {
            speaker = code != 0;
            continue;
        }
        match code {
            0xf802 | 0xffff => break,
            0xf801 => {
                n += 1;
                if n >= count {
                    break;
                }
            }
            0x20..=0x7e => lines[n].push(code as u8),
            0x8168 if lines[n].is_empty() => lines[n].extend(0x8167u16.to_be_bytes()),
            0x8100..=0xf7ff => lines[n].extend(code.to_be_bytes()),
            _ => (),
        }
    }
    let rows = lines
        .iter()
        .map(|b| decode(b).trim().to_owned())
        .collect::<Vec<_>>();
    if rows.iter().any(String::is_empty) {
        return None;
    }
    Some(rows)
}

#[test]
fn separate_negotiation_speaker_and_open_quotes() {
    let codes = [
        0xf812, 0x826c, 0x8285, 0, 0x8168, 0x41, 0x8168, 0xf801, 0x8168, 0x42, 0x8168, 0xf802,
    ];
    assert_eq!(
        answer_lines(2, codes.into_iter().map(Some)).unwrap(),
        ["“A”", "“B”"]
    );
    assert_eq!(
        answer_lines(1, [Some(65), Some(66)].into_iter()).unwrap(),
        ["AB"]
    );
    assert_eq!(answer_lines(1, [Some(0xf812), Some(65)].into_iter()), None);
}

#[test]
fn fast_forward_tracks_the_live_action_not_the_face_button() {
    let keys = vec![Action(Pad::X, "Fast-forward"), Action(Pad::A, "Next")];
    let talk = View::Actions(keys.clone());
    assert!(talk.fast_forward(Pad::X));
    assert!(!talk.fast_forward(Pad::empty()));
    assert!(!talk.fast_forward(Pad::Y));
    assert!(!View::Actions(vec![Action(Pad::X, "Skip")]).fast_forward(Pad::X));
    assert!(!View::Choice {
        opening: false,
        battle: false,
        elevator: None,
        held: None,
        help: ChoiceHelp::None,
        keys,
        rows: vec!["Yes".into(), "No".into()],
        row: 0,
    }
    .fast_forward(Pad::X));
}

// Paying Charon with coins leaves the closed panel in its open phase,
// with the first-use flag and the old count still set.
#[test]
fn closed_coin_panel_yields_to_the_balance_in_use() {
    use zakuro_core::memory::{MemoryRegion, MemoryState, Permission};
    const W: u32 = 0x08000000;
    const COINS_CLOSE: u32 = 0x404098;
    let mut m = Memory::new(false, 0x0400_0000);
    let block = m.phys.allocate(MemoryRegion::Application, 0x1000).unwrap();
    m.map(W, block.addr, 0x1000, Permission::RW, MemoryState::Private);
    let put = |m: &mut Memory, at: u32, v: u32| m.write_bytes(W + at, &v.to_le_bytes());
    assert_eq!(Balance::read(&m, W), None);

    put(&mut m, 0x8c, 1);
    put(&mut m, 0x90, 0x0010_0010);
    for (sequence, phase, open) in [
        (COINS_OPEN, 1, true),
        (COINS_OPEN, 2, true),
        (COINS_CLOSE, 4, false),
        (COINS_CLOSE, 2, false),
    ] {
        put(&mut m, 0x9fc, sequence);
        put(&mut m, 0x88, phase);
        assert_eq!(
            Balance::read(&m, W),
            open.then_some(Balance::Coins(16)),
            "{sequence:x} in phase {phase}"
        );
    }
    let page = m.phys.allocate(MemoryRegion::Application, 0x1000).unwrap();
    m.map(
        0x404000,
        page.addr,
        0x1000,
        Permission::RW,
        MemoryState::Private,
    );
    m.write_bytes(0x404fa8, &[0x60, 0x82, 0x61, 0x82, 0x62, 0x82, 0x63, 0x82]);
    assert!(updated_tables(&m));
    put(&mut m, 0x9fc, 0x403fb8);
    assert_eq!(Balance::read(&m, W), Some(Balance::Coins(16)));
    put(&mut m, 0x9fc, COINS_OPEN);
    assert_eq!(Balance::read(&m, W), None);
    // Charon now quotes a price in Macca.
    put(&mut m, 0x6c, 1704);
    put(&mut m, 0x7c, 0x0000_0102);
    assert_eq!(
        Balance::read(&m, W),
        Some(Balance::Macca {
            amount: 1704,
            change: 0
        })
    );
}

#[test]
fn whom_to_use_something_on_is_a_page_of_status_only_from_one_tab_to_another() {
    use crate::ui::camp::tests::recipients_fixture;
    let cards = |phase| {
        let mut page = recipients_fixture();
        page.stock.phase = phase;
        View::Camp(page)
    };
    let pair = |mut old: View, mut new: View, tab| {
        old.pair_recipients(&mut new, tab);
        (old, new)
    };
    let tag = |view: &View| match view {
        View::Status(v) => v.tag,
        _ => "",
    };
    // Nothing of it changes as the cursor moves or something is used.
    for tab in [None, Some((0, false)), Some((0, true)), Some((5, false))] {
        for phase in [0, 8, 19] {
            let (old, new) = pair(cards(8), cards(phase), tab);
            assert!(old == cards(8) && new == cards(phase));
        }
    }
    let (old, new) = pair(cards(8), cards(8), Some((5, true)));
    assert_eq!((tag(&old), tag(&new)), ("status", "status_transition"));
    let keys = |view: &View| match view {
        View::Status(v) => v.keys.len(),
        _ => usize::MAX,
    };
    assert_eq!((keys(&old), keys(&new)), (1, 0));
    // On the way back until the cursor is there.
    for (phase, tab) in [(8, (0, true)), (0, (0, true)), (0, (0, false))] {
        let (_, new) = pair(old.clone(), cards(phase), Some(tab));
        assert_eq!(tag(&new), "status_transition");
    }
    let (_, new) = pair(old, cards(8), Some((0, false)));
    assert!(new == cards(8));
}
