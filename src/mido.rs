//! Cathedral of Shadows menu, fusion search and inheritance.
use crate::{
    battle::{skill, skill_help, skill_icon, Entry},
    game::{ptr, read_actions, string, Action, View},
    pages::{byte, half, table, unit},
    unite::{Fusion, Recipe},
};
use zakuro_core::memory::Memory;
mod special;
mod topics;
pub(crate) use special::concealed;
pub(crate) use topics::ROWS;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub tag: &'static str,
    pub heading: String,
    pub phase: u32,
    /// This list is on its way out to the skills the new demon gets.
    pub onward: bool,
    /// The demon's own page the fusion was agreed to on. It stays in place of
    /// the skills.
    pub agreed: Option<Box<crate::status::Status>>,
    pub reveal: u8,
    pub pledge_fade: u8,
    pub horizontal: bool,
    pub row: usize,
    pub start: usize,
    pub total: usize,
    pub values: Vec<String>,
    /// The buttons below the recommended fusions, while one of those is chosen.
    pub menu: Vec<String>,
    pub parent: Option<(Vec<String>, usize)>,
    pub unregistered: Vec<bool>,
    pub limit: u8,
    pub rows: Vec<String>,
    pub species: Vec<u16>,
    pub results: Vec<Demon>,
    pub pairs: Vec<[Demon; 2]>,
    pub special: bool,
    pub components: Vec<Demon>,
    pub charges: Vec<Option<u32>>,
    pub money: u32,
    pub capacity: usize,
    pub window: usize,
    /// The first row and the chosen one of the list a sort box is over.
    pub under: [usize; 2],
    pub upcoming: Vec<u16>,
    pub candidates: Vec<Entry>,
    pub staged: Vec<Entry>,
    pub inherited: [bool; 8],
    pub help: [String; 2],
    pub keys: Vec<Action>,
    pub turn: Option<crate::status::Turn>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Demon {
    pub stock: bool,
    /// It is in the stock, but has no HP left.
    pub fallen: bool,
    pub name: String,
    pub race: String,
    pub id: u16,
    pub level: u8,
}
impl Demon {
    pub fn read(m: &Memory, id: u16) -> Option<Self> {
        let (a, n) = table(m, 0, 0, 148)?;
        let (b, count) = table(m, 1, 1, 32)?;
        let (r, nrace) = table(m, 1, 0, 40)?;
        let i = u32::from(id);
        if i == 0 || i >= count.min(n) {
            return None;
        }
        let base = a + 148 * i;
        if half(m, base)? != id {
            return None;
        }
        let race = byte(m, base + 2)? as u32;
        if race >= nrace {
            return None;
        }
        let level = byte(m, base + 3)?;
        Some(Demon {
            stock: false,
            fallen: false,
            id,
            name: string(m, b + 32 * i, 32)?,
            race: string(m, r + 40 * race, 16)?,
            level,
        })
    }
}

fn in_stock(m: &Memory, s: u32, id: u16) -> bool {
    (0..24).any(|slot| half(m, s + 0x604 * slot + 0x162) == Some(id))
}

// The scan controller owns its parents after they leave live stock.
// Keep the artwork in sync with the displayed guest picture. Input, including
// Skip, must still be sampled from the current strip.
#[derive(Debug, Clone, PartialEq)]
pub struct Scan {
    pub parents: Vec<Demon>,
    pub display: ScanFrame,
    queued: [ScanFrame; 3],
    pub keys: Vec<Action>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stamp {
    Portrait,
    Scanned(u8),
    Error(u8),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScanFrame {
    pub cards: [Stamp; 3],
    pub fade: u8,
    pub current: Option<usize>,
    pub done: bool,
}

impl ScanFrame {
    pub fn error(&self) -> bool {
        matches!(self.cards[0], Stamp::Error(_))
    }

    /// Whether all of so many demons are scanned, and nothing went wrong.
    pub fn complete(&self, n: usize) -> bool {
        let cards = &self.cards[..n.min(3)];
        !cards.is_empty() && cards.iter().all(|card| matches!(card, Stamp::Scanned(8..)))
    }

    pub fn count(&self) -> usize {
        self.cards
            .iter()
            .filter(|card| matches!(card, Stamp::Scanned(1..) | Stamp::Error(1..)))
            .count()
    }
}

impl Scan {
    #[cfg(test)]
    pub fn of(parents: Vec<Demon>, cards: [Stamp; 3]) -> Self {
        let display = ScanFrame {
            cards,
            fade: 0,
            current: None,
            done: false,
        };
        Self {
            parents,
            display,
            queued: [display; 3],
            keys: vec![],
        }
    }

    pub fn read(m: &Memory) -> Option<Self> {
        let f = ptr(m, 0x43dd68)?;
        if m.plain_read32(f + 0x400)? != 23 {
            return None;
        }
        let u = ptr(m, 0x43dd90)?;
        let phase = m.plain_read32(u + 4)?;
        let accident = byte(m, u + 0x20)? == 1;
        if !matches!(phase, 1..=3 | 6) && !(accident && phase == 4) {
            return None;
        }
        let n = half(m, u + 0x1e)?;
        if !(2..=3).contains(&n) {
            return None;
        }
        let mut parents = Vec::new();
        let mut states = [0; 3];
        for i in 0..u32::from(n) {
            let mut d = Demon::read(m, half(m, u + 0xe + i * 2)?)?;
            d.level = u8::try_from(half(m, u + 0x16 + i * 2)?).ok()?;
            parents.push(d);
            states[i as usize] = m.plain_read32(u + 0x660 + 0x8c * i)?;
        }
        let display = scan_frame(
            phase,
            m.plain_read32(u + 8)?,
            accident,
            &states[..parents.len()],
        );
        let keys = match read_actions(m, true) {
            Some(View::Actions(keys)) => keys,
            _ => vec![],
        };
        Some(Self {
            parents,
            display,
            queued: [display; 3],
            keys,
        })
    }

    pub fn present_after(&mut self, previous: &Self) {
        if self.parents == previous.parents {
            let [display, a, b] = previous.queued;
            self.queued = [a, b, self.display];
            self.display = display;
        }
    }
}

// IV's scan windows at 0x403404 / 0x403414. The cursor starts five
// logic ticks before the sweep and clears five ticks after (0x329fd0).
const SWEEPS: [(u32, u32); 3] = [(65, 160), (205, 285), (340, 415)];
fn scan_frame(phase: u32, tick: u32, accident: bool, states: &[u32]) -> ScanFrame {
    let mut frame = ScanFrame {
        cards: [Stamp::Portrait; 3],
        // U+8 counts the fade-in during phase 2. Carry it through the
        // same display queue as the portraits, including the black lead-in.
        fade: match phase {
            1 => 255,
            2 => 255 - fade_amount(tick.saturating_sub(1)),
            _ => 0,
        },
        current: None,
        done: phase == 6 && !accident,
    };
    if phase < 3 {
        return frame;
    }
    for (i, &state) in states.iter().enumerate() {
        let (start, end) = SWEEPS[i];
        let fade = (state >> 16).min(8) as u8;
        // The accident flag is known at payment. Reveal only when the
        // movie restarts each seal, including a jump here via Skip.
        frame.cards[i] = if accident && (phase >= 4 || tick >= 655 + 4 * i as u32) {
            Stamp::Error(if phase >= 4 { 8 } else { fade })
        } else if phase == 6 || state as u16 == 2 {
            Stamp::Scanned(8)
        } else if tick >= end + 5 {
            Stamp::Scanned(fade)
        } else {
            if tick >= start - 5 {
                frame.current = Some(i);
            }
            Stamp::Portrait
        };
    }
    frame
}

const FIELDS: [&str; 14] = [
    "Demon to Include",
    "Demon to Exclude",
    "More",
    "Top 10",
    "New Demons Only",
    "Even More",
    "Race",
    "Demon",
    "Skill Type",
    "Skill Name",
    "Affinities",
    "Additional Options",
    "Include Compendium",
    "Exclude Element Race",
];
const TYPES: [&str; 20] = [
    "Phys",
    "Gun",
    "Fire",
    "Ice",
    "Elec",
    "Force",
    "Almighty",
    "Light",
    "Dark",
    "Healing",
    "Special",
    "Status Ailment",
    "Strengthen",
    "Weaken",
    "Other",
    "Affinity",
    "Pleroma",
    "Auto-Life Aid",
    "Auto-Mana Aid",
    "Auto-Item",
];
const AFFINITIES: [&str; 8] = [
    "Phys", "Gun", "Fire", "Ice", "Elec", "Force", "Light", "Dark",
];
const ANY: &str = "Don't specify";

fn filter_name(m: &Memory, field: usize, id: u16) -> Option<String> {
    if matches!(field, 0 | 1 | 6 | 7 | 9) && id == 0 {
        return Some(ANY.into());
    }
    Some(match field {
        0 | 1 | 7 => Demon::read(m, id)?.name,
        6 => {
            let (r, n) = table(m, 1, 0, 40)?;
            let i = u32::from(id);
            if i >= n {
                return None;
            }
            string(m, r + i * 40, 16)?
        }
        8 if id == 255 => ANY.into(),
        8 => TYPES.get(id as usize)?.to_string(),
        9 => skill(m, id.into())?.0,
        10 if id == 65535 => ANY.into(),
        10 => AFFINITIES.get(id as usize)?.to_string(),
        _ => return None,
    })
}

// Field values are committed separately from the moving dropdown cursor.
fn applied(m: &Memory, s: u32, field: usize) -> Option<String> {
    let b = |offset| byte(m, s + 0x1ec34 + offset);
    let h = |offset| half(m, s + 0x1ec34 + offset);
    let flag = |offset| Some(if b(offset)? != 0 { "On" } else { "Off" }.into());
    let section = |offset| Some(if b(offset)? != 0 { "-" } else { "+" }.into());
    match field {
        0 | 1 => {
            let offset = 2 * field as u32;
            let slot = h(offset)?;
            let id = h(4 + offset)?;
            if id == 0 {
                return Some(ANY.into());
            }
            unit(m, s, u8::try_from(slot).ok()?)
                .filter(|u| u.species == id)
                .map(|u| u.name)
        }
        2 => section(16),
        3 => flag(23),
        4 => flag(22),
        5 => section(17),
        6 | 7 => filter_name(m, field, h(8 + 2 * (field as u32 - 6))?),
        8 => filter_name(m, field, b(21)?.into()),
        9 => filter_name(m, field, h(12)?),
        10 => filter_name(m, field, h(14)?),
        11 => section(18),
        12 => flag(19),
        13 => flag(20),
        _ => None,
    }
}

fn dropdown(
    m: &Memory,
    f: u32,
    s: u32,
    field: usize,
    range: std::ops::Range<usize>,
    n: usize,
) -> Option<Vec<String>> {
    if field <= 1 {
        let mut choices = vec![ANY.into()];
        // Camp may be sorted differently from the fusion stock order.
        for index in 0..24 {
            let slot = byte(m, s + 0x917c + index)?;
            if slot != 255 {
                choices.push(unit(m, s, slot)?.name);
            }
        }
        if choices.len() != n {
            return None;
        }
        return Some(choices.get(range)?.to_vec());
    }
    let (at, count) = match field {
        6 => (0xf22, m.plain_read32(f + 0x1380)? as usize),
        7 => (0x5c0, m.plain_read32(f + 0x137c)? as usize),
        8 => (0, TYPES.len()),
        9 => (0xf92, m.plain_read32(f + 0x1384)? as usize),
        10 => (0, AFFINITIES.len()),
        _ => return None,
    };
    if count != n - 1 || (field == 6 && count > 56) {
        return None;
    }
    range
        .map(|i| {
            if i == 0 {
                return Some(ANY.into());
            }
            let k = (i - 1) as u32;
            let id = if at == 0 {
                k as u16
            } else {
                half(m, f + at + 2 * k)?
            };
            filter_name(m, field, id)
        })
        .collect()
}

// The shortcut from Recommended bypasses both search cursors. C+AD is
// the absolute recommended row, or 3 on the command rail. F+9431 stays
// set across X, manual selection and Y returning to the preview.
fn recommended_lesson(m: &Memory, f: u32, c: u32, phase: u32) -> Option<Fusion> {
    let index = byte(m, c + 0xad)?;
    if index >= 3 {
        return None;
    }
    let at = f + 0x9438 + 8 * u32::from(index);
    let raw = u64::from(m.plain_read32(at)?) | (u64::from(m.plain_read32(at + 4)?) << 32);
    let recipe = Recipe::read(raw)?;
    let result = recipe.result;
    let skills = |at: u32, n: u32| {
        (0..n)
            .map(|i| half(m, at + 2 * i).filter(|id| (1..=500).contains(id)))
            .collect::<Option<Vec<_>>>()
    };
    if phase == 19 {
        // The automatic preview has no staged count in F. The status
        // widget publishes all visible skills, including zero-cost passives.
        let h = ptr(m, 0x44e190)?;
        let n = m.plain_read32(h + 0x4f0)?;
        let row = m.plain_read32(h + 0x4f4)?;
        if half(m, h + 0x47e)? != result || n > 8 || row >= n {
            return None;
        }
        return Some(Fusion::Lesson {
            result,
            source: vec![],
            row: row as usize,
            staged: skills(h + 0x482, n)?,
            confirm: true,
        });
    }
    let w = |off| m.plain_read32(f + off);
    let n = w(0x9220)?;
    let row = w(0x9224)?.checked_add(w(0x9228)?)?;
    let staged = w(0x926c)?;
    if !matches!(w(0x9204)?, 6 | 7) || n > 96 || row >= n || staged > 8 {
        return None;
    }
    Some(Fusion::Lesson {
        result,
        source: skills(f + 0x9020, n)?,
        row: row as usize,
        staged: skills(f + 0x9010, staged)?,
        confirm: false,
    })
}

// The two Recommended draws at 0x1f265c/0x1f2d20 call 0x29ed08.
// Bit 1 of +0x2e is registration. Bit 1 of +0x16 only means seen.
fn unregistered(m: &Memory, s: u32, id: u16) -> Option<bool> {
    Some(half(m, s + 0xc1f8 + 52 * u32::from(id) + 0x2e)? & 2 == 0)
}

fn staged_matches(m: &Memory, h: u32, staged: &[Entry]) -> bool {
    staged
        .iter()
        .enumerate()
        .all(|(i, entry)| half(m, h + 0x482 + 2 * i as u32).map(u32::from) == entry.id)
}

fn keys_for_lobby(keys: &[Action]) -> bool {
    keys.iter().any(|k| k.1 == "Back")
        && !keys
            .iter()
            .any(|k| matches!(k.1, "Zoom in" | "Zoom out" | "Sort"))
}

// 0x29d100 computes quotes while drawing unselected rows, without publishing
// them in the recipe array. Read only the registered parents visible here.
// The active row always uses the controller's quote instead.
fn book_cost(m: &Memory, s: u32, id: u16) -> Option<u32> {
    let (base, n) = table(m, 0, 0, 148)?;
    let key = u32::from(id);
    if key >= n {
        return None;
    }
    let base = base + 148 * key;
    let rec = s + 0xc1f8 + 52 * key;
    let level = u32::from(byte(m, rec)?);
    // The 52-byte record stores the registered stats, but the guest
    // recomputes HP and MP from level before evaluating the price.
    let mut stats = 0;
    for j in 0..5 {
        stats += u32::from(half(m, rec + 2 + 2 * j)?);
    }
    let vital = |at: u32, scale: u32| -> Option<u32> {
        let value =
            u32::from(half(m, base + 20 + 2 * at)?) + level * u32::from(byte(m, base + 24 + at)?);
        Some((value * scale / 100).min(9999))
    };
    let (rules, rows) = table(m, 34, 0, 4)?;
    if rows < 5 {
        return None;
    }
    let exp = |i: u32| Some(m.plain_read32(rules + 4 * i)? as f32 * 0.01);
    let points = ((vital(0, 100)? as f32 / exp(0)?).powf(exp(1)?)
        + (vital(1, 45)? as f32 / exp(2)?).powf(exp(3)?)
        + (stats as f32).powf(exp(4)?)) as u32;
    let (ranks, n) = table(m, 6, 1, 4)?;
    let (values, nv) = table(m, 34, 2, 4)?;
    let mut inherent = [0; 8];
    let mut affinity = [0; 8];
    for i in 0..8 {
        inherent[i] = half(m, base + 60 + 2 * i as u32)?;
        affinity[i] = half(m, base + 108 + 2 * i as u32)? >> 10;
    }
    // Natural skills each contribute their rank. Added skills contribute
    // only the most expensive rank. Passive resistances affect the score.
    let mut learned = 0;
    let mut natural = 0u32;
    for i in 0..8 {
        let original = u32::from(inherent[i]);
        let rank = |id: u32| -> Option<u32> {
            if id >= n {
                return None;
            }
            let at = ranks + 4 * id;
            if u32::from(half(m, at)?) != id {
                return None;
            }
            Some(u32::from(byte(m, at + 3)? & 31))
        };
        let value = |rank: u32| {
            if rank < nv {
                m.plain_read32(values + 4 * rank)
            } else {
                None
            }
        };
        if original != 0 {
            natural = natural.checked_add(value(rank(original)?)?)?;
        }
        let skill = half(m, rec + 28 + 2 * i as u32)?;
        if skill == 0 {
            continue;
        }
        if !inherent.contains(&skill) {
            learned = learned.max(rank(u32::from(skill))?);
        }
        if (401..=500).contains(&skill) {
            let (passives, len) = table(m, 4, 1, 60)?;
            let index = u32::from(skill) - 401;
            if index >= len {
                return None;
            }
            let effect = m.plain_read32(passives + 60 * index + 56)?;
            let element = ((effect >> 11) & 31) as usize;
            if (effect >> 6) & 31 == 5 && element < 8 {
                let upgrade = *([0, 5, 1, 3, 4].get(((effect >> 16) & 15) as usize)?);
                let current = affinity[element];
                if matches!(
                    (current, upgrade),
                    (0 | 2, _) | (1, 3 | 4) | (3, 4) | (5, 1 | 3 | 4)
                ) {
                    affinity[element] = upgrade;
                }
            }
        }
    }
    let (types, n) = table(m, 34, 1, 4)?;
    if n < 7 || learned >= nv {
        return None;
    }
    let mut score = 0;
    for kind in affinity {
        let i = *[1u32, 3, 0, 4, 5, 2].get(kind as usize)?;
        score += (m.plain_read32(types + i * 4)? as i32) / 100;
    }
    let resistance = (level as f32
        * (score.max(0) as f32).powf(m.plain_read32(types + 24)? as f32 * 0.01))
        as u32;
    let (weights, n) = table(m, 34, 3, 4)?;
    if n < 4 {
        return None;
    }
    let mut total = 0u32;
    for (i, v) in [
        points,
        resistance,
        natural,
        m.plain_read32(values + 4 * learned)?,
    ]
    .into_iter()
    .enumerate()
    {
        total = total.checked_add(v.checked_mul(m.plain_read32(weights + i as u32 * 4)?)?)?;
    }
    total = total.checked_mul(u32::from(half(m, base + 58)?) / 10)?;
    if byte(m, s + 0x24bb0)? == 2 {
        total = total.checked_mul(3)?;
    }
    let flags = byte(m, s + 0x9823)?;
    for (mask, ratio) in [(32, 0.5f32), (16, 0.8), (8, 0.9), (4, 0.95)] {
        if flags & mask != 0 {
            total = (total as f32 * ratio) as u32;
            break;
        }
    }
    Some(total.min(99_999_999))
}

// Both transitions use ten logic steps. At full black the controllers
// can remain stationary for several display ticks while loading.
fn fade_amount(step: u32) -> u8 {
    ((step.min(10) * 255 + 5) / 10) as u8
}

impl Page {
    pub fn hold_pledge(&mut self, m: &Memory) -> bool {
        let Some(f) = ptr(m, 0x43dd68) else {
            return false;
        };
        self.pledge_fade = match m.plain_read32(f + 0x400) {
            Some(21 | 28) => 0, // Waiting for the last spoken line.
            // F+3fc restarts on entering phase 22. The displayed upper
            // image begins to darken at tick 3 and reaches black at 12.
            Some(22) => fade_amount(m.plain_read32(f + 0x3fc).unwrap_or(12).saturating_sub(2)),
            _ => return false,
        };
        self.tag = "fusion_pledge";
        true
    }

    /// What the page is called while one of the buttons is chosen. All three
    /// menus have the recommended fusions above them.
    pub(crate) fn lobby(&self) -> Option<&'static str> {
        match (self.tag, self.menu.first().map(String::as_str)) {
            ("fusion_recommended", Some("Search")) => Some("fusion_method"),
            ("fusion_recommended", Some("View")) => Some("compendium_method"),
            ("fusion_recommended", _) => Some("mido"),
            (tag @ ("mido" | "fusion_method" | "compendium_method"), _) => Some(tag),
            _ => None,
        }
    }

    /// Whether a skill is on its way to the demon to be, or back. The page
    /// itself stays.
    pub(crate) fn handing(&self) -> bool {
        self.tag == "fusion_inherit" && matches!(self.phase, 16..=18)
    }

    pub(crate) fn transitioning(&self) -> bool {
        matches!(self.phase, 9 | 16..=18 | 31 | 33)
    }

    // The camp controller withdraws the list before publishing the
    // replacement. Keep the old sheet read-only during just that handoff.
    pub(crate) fn hold_sheet(&self, m: &Memory) -> bool {
        let phase = ptr(m, 0x43dd68).and_then(|f| m.plain_read32(f + 0x400));
        let camp = || ptr(m, 0x43da90).and_then(|c| m.plain_read32(c + 0x18));
        match (self.tag, phase) {
            (_, Some(31 | 32)) => true,
            ("fusion_special", Some(15))
            | ("fusion_inherit", Some(15 | 19 | 27))
            | ("fusion_confirm", Some(15))
                if self.special =>
            {
                true
            }
            ("fusion_confirm" | "fusion_inherit", Some(0 | 2 | 33)) => {
                matches!(camp(), Some(2 | 32))
            }
            ("mido" | "fusion_method" | "compendium_method", Some(2)) => {
                matches!(camp(), Some(2 | 3))
            }
            ("fusion_method", Some(0)) => true,
            ("fusion_result", Some(2 | 36)) => self.special,
            _ => false,
        }
    }

    // The pair cursor settles 20 ticks before the name band arrives,
    // then the left-side attributes finish sliding in another 12 ticks later.
    // Advance at guest cadence, including ticks without a host redraw.
    pub fn advance_reveal(&mut self, previous: &Self) {
        if self.tag != "fusion_pairs" || self.phase != 13 {
            return;
        }
        if self.reveal == 1 {
            if matches!(previous.tag, "fusion_result" | "fusion_open") {
                self.tag = "fusion_open";
            } else {
                self.reveal = 0;
            }
        } else if previous.reveal > 0 && previous.reveal <= 32 {
            self.reveal = previous.reveal + 1;
            if self.reveal <= 21 {
                self.tag = "fusion_open";
            }
        }
    }
    pub fn read(m: &Memory, returning: bool) -> Option<Self> {
        let f = ptr(m, 0x43dd68)?;
        let c = ptr(m, 0x43da90)?;
        let root = ptr(m, 0x43da2c)?;
        let s = ptr(m, 0x43e2ac)?;
        let w = |off| m.plain_read32(f + off);
        let phase = w(0x400)?;
        let active = if phase == 33 { w(0x408)? } else { phase };
        if phase == 3 {
            return topics::read(m, f, s, root);
        }
        let shortcut = matches!(active, 15..=19) && byte(m, f + 0x9431)? == 1;
        let special =
            matches!(active, 26 | 27) || (matches!(active, 12 | 15..=19) && w(0x420)? == 1);
        let current = if special && matches!(active, 12 | 26 | 27) {
            special::read(m, f, active)?
        } else if shortcut {
            recommended_lesson(m, f, c, active)?
        } else {
            Fusion::read(f, |a| m.plain_read32(a))?
        };
        let Some(View::Actions(keys)) = read_actions(m, true) else {
            return None;
        };
        let notice = keys.iter().any(|k| k.1 == "Next");
        if notice
            && active != 27
            && !(special && matches!(current, Fusion::Lesson { .. }))
            && !matches!(current, Fusion::Pairs { sort: false, .. })
        {
            return None;
        }
        let mut v = Self {
            turn: None,
            tag: "mido",
            phase,
            agreed: None,
            onward: phase == 33 && matches!(active, 13 | 27) && w(0x40c)? == 15,
            reveal: 0,
            pledge_fade: 0,
            horizontal: false,
            row: 0,
            heading: "Cathedral of Shadows".to_owned(),
            start: 0,
            total: 0,
            values: vec![],
            menu: vec![],
            parent: None,
            unregistered: vec![],
            limit: byte(m, s + 0x106)?,
            rows: vec![],
            species: vec![],
            pairs: vec![],
            special,
            components: vec![],
            charges: vec![],
            money: 0,
            capacity: 0,
            window: 0,
            under: [0; 2],
            upcoming: vec![],
            results: vec![],
            candidates: vec![],
            staged: vec![],
            inherited: [false; 8],
            help: [0x4d0, 0x510].map(|off| string(m, root + off, 64).unwrap_or_default()),
            keys,
        };
        let demon = |id: u16, owned: bool| -> Option<Demon> {
            let mut result = Demon::read(m, id)?;
            if owned {
                for slot in 0..24 {
                    let at = s + 0x604 * slot;
                    if half(m, at + 0x162) == Some(id) {
                        result.level = byte(m, at + 0x164)?;
                        result.stock = true;
                        result.fallen = half(m, at + 0x146)? == 0;
                        break;
                    }
                }
            }
            Some(result)
        };
        let parents = |r: &Recipe| {
            let parent = |i: usize| {
                let id = r.parents[i];
                let mut d = demon(id, !r.from_book[i])?;
                if r.from_book[i] {
                    d.level = byte(m, s + 0xc1f8 + 52 * u32::from(id))?;
                }
                Some(d)
            };
            Some([parent(0)?, parent(1)?])
        };
        let sort = |count: u32| {
            let z = ptr(m, 0x43dd24)?;
            let i = m.plain_read32(z + 0x7a8)?;
            (m.plain_read32(z + 0x798)? == count && i < count).then_some(i as usize)
        };
        match current {
            Fusion::Recommended(list) => {
                // On entry the field strip (Zoom) and the tutorial confirmation
                // can coexist with fully populated recommended recipes. The
                // lobby only accepts input once its own Back key is present.
                let selected = byte(m, c + 0xad)? as usize;
                let changing_sheet =
                    selected < list.len() && v.keys.iter().any(|key| key.1 == "Profile");
                // On the way back the command rail is live while the
                // Profile and Skill hints retract. Initial entry stays gated.
                let back_on_rail =
                    returning && selected == 3 && matches!(m.plain_read32(c + 0x6c)?, 2 | 4);
                // The lower screen has it by the time its keys begin to come
                // up, and takes them once they are there.
                let strip = byte(m, root + 0x10)?;
                let coming = strip == 1 && !changing_sheet && !back_on_rail;
                if m.plain_read32(c + 0x18)? != 6
                    || (!changing_sheet && !back_on_rail && !matches!(strip, 1 | 2))
                    || !keys_for_lobby(&v.keys)
                {
                    return None;
                }
                let n = m.plain_read32(c + 0x6c)?;
                v.row = m.plain_read32(c + 0x7c)? as usize;
                let labels: &[&str] = match (m.plain_read32(c + 0x24)?, n) {
                    (_, 4) => &["Fusion", "Book", "Status", "Talk"],
                    (_, 2) if v.help[0].contains("Fusion") => {
                        v.tag = "fusion_method";
                        &["Search", "Special"]
                    }
                    (_, 2)
                        if v.help[0].contains("Compendium") || v.help[0].contains("Overwrite") =>
                    {
                        v.tag = "compendium_method";
                        &["View", "Register"]
                    }
                    _ => return None,
                };
                v.horizontal = true;
                v.rows = labels.iter().map(|x| x.to_string()).collect();
                for r in list {
                    v.results.push(demon(r.result, false)?);
                    v.pairs.push(parents(&r)?);
                    v.unregistered.push(unregistered(m, s, r.result)?);
                }
                if selected < v.results.len() {
                    v.tag = "fusion_recommended";
                    v.horizontal = false;
                    v.row = selected;
                    v.menu = v.rows;
                    v.rows = v.results.iter().map(|d| d.name.clone()).collect();
                    v.help = crate::status::normal_attack_help(m);
                }
                if coming {
                    v.phase = 31;
                    v.keys.clear();
                }
            }
            Fusion::Conditions { row, child } => {
                v.tag = "fusion_conditions";
                v.heading = "Fusion Search".into();
                v.row = row;
                v.start = w(0x50c)? as usize;
                v.total = w(0x504)? as usize;
                let visible = w(0x4f8)? as usize;
                if visible > 8 || v.start + visible > v.total || v.total > FIELDS.len() {
                    return None;
                }
                v.rows = FIELDS[v.start..v.start + visible]
                    .iter()
                    .map(|x| x.to_string())
                    .collect();
                v.values = (v.start..v.start + visible)
                    .map(|field| applied(m, s, field))
                    .collect::<Option<_>>()?;
                if let Some((i, n)) = child {
                    let field = v.start + row;
                    v.heading = FIELDS[field].into();
                    v.tag = "fusion_filter";
                    v.parent = Some((std::mem::take(&mut v.rows), row));
                    v.total = n;
                    v.start = w(0x570)? as usize;
                    v.row = i.checked_sub(v.start)?;
                    let visible = w(0x55c)? as usize;
                    if visible > 8 || v.start + visible > n {
                        return None;
                    }
                    v.rows = dropdown(m, f, s, field, v.start..v.start + visible, n)?;
                }
            }
            Fusion::Result {
                species,
                row,
                sort: modal,
            } => {
                if active == 27 {
                    let result = *species.get(row)?;
                    v.tag = if notice {
                        "fusion_special_notice"
                    } else {
                        "fusion_special"
                    };
                    v.heading = "Special".into();
                    v.components = special::components(m, f, s, result)?;
                    let d = special::entry(m, f, s, result)?;
                    v.unregistered.push(unregistered(m, s, result)?);
                    v.rows.push(d.name.clone());
                    v.results.push(d);
                    v.total = 1;
                    v.charges.push(Some(w(0x418)?));
                    v.money = m.plain_read32(s + 0x8c)?;
                    // The help follows the viewed result or parent, even when
                    // the incomplete recipe still hides its result.
                    let focused = match byte(m, f + 0x6ce0)? {
                        0 => v.results.first(),
                        i => v.components.get(usize::from(i - 1)),
                    };
                    v.help = if focused.is_none_or(|d| d.name == "???") {
                        [
                            "Ailment resistance: ?".into(),
                            "Normal attack: ? element x ? hits, ?".into(),
                        ]
                    } else {
                        crate::status::normal_attack_help(m)
                    };
                } else {
                    v.tag = "fusion_result";
                    v.heading = "Search Results".into();
                    v.horizontal = byte(m, s + 0x1ec4c)? == 0;
                    v.total = species.len();
                    let limit = if v.horizontal { 4 } else { 8 };
                    // The card and list cursors track the same species but
                    // keep independent first rows across Switch.
                    let scroll = w(match (special, v.horizontal) {
                        (true, true) => 0x9320,
                        (true, false) => 0x9294,
                        (false, true) => 0x6260,
                        (false, false) => 0x61d4,
                    })? as usize;
                    v.start = scroll.min(row).max(row.saturating_sub(limit - 1));
                    v.row = row - v.start;
                    for &id in species.iter().skip(v.start).take(limit) {
                        let d = if special {
                            special::entry(m, f, s, id)?
                        } else {
                            Demon {
                                stock: in_stock(m, s, id),
                                ..demon(id, false)?
                            }
                        };
                        v.rows.push(d.name.clone());
                        v.unregistered.push(unregistered(m, s, id)?);
                        v.results.push(d);
                    }
                    if modal {
                        v.under = [v.start, v.row];
                        v.start = 0;
                        v.tag = "fusion_sort";
                        v.heading = "Sort".into();
                        v.row = sort(4)?;
                        v.rows = ["Race", "Level", "Unregistered", "Alphabetic"]
                            .map(String::from)
                            .to_vec();
                    }
                }
            }
            Fusion::Pairs {
                options,
                row,
                sort: modal,
            } => {
                v.tag = if notice {
                    "fusion_notice"
                } else {
                    "fusion_pairs"
                };
                // The pair cursor starts publishing rows before the guest
                // has replaced Mido with the result and attributes.
                if !modal && !notice && phase == 13 && w(0x6c7c)? == 6 && w(0x45c)? == u32::MAX {
                    v.reveal = 1;
                }
                v.heading = "Combination".into();
                v.row = row;
                let first = options.first()?;
                v.results.push(Demon {
                    stock: in_stock(m, s, first.result),
                    ..demon(first.result, false)?
                });
                v.help = crate::status::normal_attack_help(m);
                v.money = m.plain_read32(s + 0x8c)?;
                let quote = w(0x418)?;
                v.window = w(0x6ca0)? as usize;
                let mut prices = std::collections::HashMap::new();
                for (i, r) in options.into_iter().enumerate() {
                    v.charges.push(if !r.from_book.contains(&true) {
                        Some(0)
                    } else if i == row {
                        Some(quote)
                    } else if (v.window..v.window.saturating_add(6)).contains(&i) {
                        r.parents
                            .iter()
                            .zip(r.from_book)
                            .filter(|(_, pay)| *pay)
                            .try_fold(0u32, |sum, (&id, _)| {
                                let charge =
                                    *prices.entry(id).or_insert_with(|| book_cost(m, s, id));
                                sum.checked_add(charge?)
                            })
                    } else {
                        None
                    });
                    v.pairs.push(parents(&r)?);
                    v.rows.push(
                        match r.from_book {
                            [false, false] => "",
                            [true, true] => "Both from Compendium",
                            [false, true] => "Right from Compendium",
                            [true, false] => "Left from Compendium",
                        }
                        .to_owned(),
                    )
                }
                if modal {
                    v.under = [v.window, v.row];
                    v.start = 0;
                    v.tag = "fusion_sort";
                    v.heading = "Sort".into();
                    v.row = sort(4)?;
                    v.rows = ["Race", "Level", "Price", "Alphabetic"]
                        .map(String::from)
                        .to_vec();
                    v.help =
                        [0x4d0, 0x510].map(|off| string(m, root + off, 64).unwrap_or_default());
                }
            }
            Fusion::Lesson {
                result: id,
                source,
                row,
                staged,
                confirm,
            } => {
                let result = demon(id, false)?;
                v.tag = if notice {
                    "fusion_skill_notice"
                } else if confirm {
                    "fusion_confirm"
                } else {
                    "fusion_inherit"
                };
                v.heading = format!(
                    "{}    /    {}",
                    if confirm { "Confirm" } else { "Select Skills" },
                    result.name
                );
                // 0x29cb94 counts the four demon Skill Expansion flags, not
                // Flynn's slots or the current number of staged skills.
                let flags = byte(m, s + 0x982d)?;
                v.capacity = 4 + (flags & 0x78).count_ones() as usize;
                v.window = if confirm { 0 } else { w(0x9228)? as usize };
                let (base, _) = table(m, 0, 0, 148)?;
                let at = base + 148 * u32::from(id);
                for n in 0..8 {
                    let off = at + 76 + 4 * n;
                    let level = half(m, off)?;
                    let id = half(m, off + 2)?;
                    if level == 0 || id == 0 {
                        break;
                    }
                    if let Some(icon) = skill_icon(m, id.into()) {
                        v.upcoming.push(icon);
                    }
                }
                v.results.push(result);
                let demon_cost = crate::battle::DemonCost::read(m, s)?;
                let entry = |id: u16| -> Option<Entry> {
                    let id = u32::from(id);
                    let (name, base) = skill(m, id)?;
                    let cost = demon_cost.apply(base);
                    Some(Entry {
                        rank: 0,
                        name,
                        icon: skill_icon(m, id),
                        detail: format!("{cost} MP"),
                        id: Some(id),
                    })
                };
                v.candidates = source.into_iter().map(entry).collect::<Option<_>>()?;
                v.staged = staged.into_iter().map(entry).collect::<Option<_>>()?;
                v.row = row;
                if confirm {
                    // On both automatic and manual confirmation the status
                    // widget owns the cursor and per-slot inheritance marks.
                    // Its previous list can survive X Change and re-entry.
                    let status = ptr(m, 0x44e190).filter(|&h| {
                        half(m, h + 0x47e) == Some(id)
                            && m.plain_read32(h + 0x4f0) == Some(v.staged.len() as u32)
                            && staged_matches(m, h, &v.staged)
                    });
                    if let Some(h) = status {
                        for (i, inherited) in
                            v.inherited.iter_mut().take(v.staged.len()).enumerate()
                        {
                            *inherited = byte(m, h + 0x4c2 + i as u32)? != 0;
                        }
                    }
                    if !shortcut {
                        v.row = status
                            .and_then(|h| m.plain_read32(h + 0x4f4))
                            .filter(|&r| (r as usize) < v.staged.len())
                            .unwrap_or(w(0x91c0)?) as usize;
                    }
                }
                let source = if confirm { &v.staged } else { &v.candidates };
                v.rows = source.iter().map(|e| e.name.clone()).collect();
                if let Some(e) = source.get(v.row) {
                    let help = skill_help(m, e.id?).unwrap_or_else(|| e.name.clone());
                    let mut lines = help.lines();
                    v.help = std::array::from_fn(|_| lines.next().unwrap_or_default().to_owned())
                }
            }
        }
        if v.row >= v.rows.len() {
            return None;
        }
        v.species = v
            .results
            .iter()
            .chain(v.pairs.iter().flatten())
            .chain(v.components.iter().filter(|d| d.name != "???"))
            .map(|d| d.id)
            .collect();
        Some(v)
    }
}

#[cfg(test)]
mod scan_tests {
    use super::*;
    #[test]
    fn skip_restarts_the_sprite_timer_without_revealing_either_parent_again() {
        assert_eq!(
            scan_frame(1, 655, false, &[0x80001; 2]).cards[0],
            Stamp::Portrait
        );
        for state in [2, 0x10002] {
            let frame = scan_frame(3, 655, false, &[state; 2]);
            assert_eq!(frame.cards[0], Stamp::Scanned(8));
            assert_eq!(frame.current, None);
        }
        assert!(scan_frame(6, 0, false, &[0; 2]).done);
    }
    #[test]
    fn scan_enters_from_black_once_the_loading_phase_finishes() {
        let mask = |phase, tick| scan_frame(phase, tick, false, &[1; 2]).fade;
        assert_eq!(mask(1, 4), 255);
        assert_eq!(mask(2, 1), 255);
        for step in 1..=10 {
            assert_eq!(mask(2, step + 1), 255 - fade_amount(step));
        }
        assert_eq!(mask(2, 14), 0);
        assert_eq!(mask(3, 0), 0);
    }
    #[test]
    fn all_three_sweeps_release_before_their_first_stamp() {
        for (i, (start, end)) in SWEEPS.into_iter().enumerate() {
            let at = |tick| scan_frame(3, tick, false, &[1; 3]);
            assert_eq!(at(start - 6).current, None);
            assert_eq!(at(start - 5).current, Some(i));
            assert_eq!(at(end + 4).current, Some(i));
            assert_eq!(at(end + 5).current, None);
            assert_eq!(at(end + 5).cards[i], Stamp::Scanned(0));
        }
        assert_eq!(scan_frame(3, 337, false, &[1; 2]).current, None);
    }
    #[test]
    fn accident_replaces_seals_separately_and_persists_through_dialogue() {
        let before = scan_frame(3, 654, true, &[0x80001; 2]);
        assert!(!before.error());
        let first = scan_frame(3, 655, true, &[1, 2]);
        assert_eq!(
            first.cards,
            [Stamp::Error(0), Stamp::Scanned(8), Stamp::Portrait]
        );
        let mut scan = Scan {
            parents: vec![],
            display: before,
            queued: [before; 3],
            keys: vec![],
        };
        for i in 0..4 {
            let prev = scan.clone();
            scan.display = first;
            scan.present_after(&prev);
            assert_eq!(scan.display.error(), i == 3);
        }
        assert_eq!(
            scan_frame(3, 659, true, &[0x40001, 1]).cards,
            [Stamp::Error(4), Stamp::Error(0), Stamp::Portrait]
        );
        for phase in [4, 6] {
            let result = scan_frame(phase, 0, true, &[0x80001; 2]);
            assert!(result.error() && !result.done);
            assert_eq!(result.count(), 2);
        }
    }
}
