//! IV USA Main, Challenge and Delivery quest sheets.
use crate::game::{ptr, read_actions, string, Action, View};
use crate::pages::{half, table};
use zakuro_core::memory::Memory;
#[derive(Debug, Clone, PartialEq)]
pub struct QuestRow {
    pub id: u16,
    pub name: String,
    pub new: bool,
    pub icon: Option<u16>,
    pub status: &'static str,
    pub done: bool,
}
/// Where the game has its own page, when that came over a scene and not from
/// Camp. The count is of its steps, each of two ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Away,
    Comes(u32),
    Rests,
    Goes(u32),
}

impl Stage {
    fn read(m: &Memory) -> Self {
        if crate::camp::open(m) {
            return Self::Away;
        }
        let at = |a| m.plain_read32(ptr(m, 0x43dd50)? + a);
        let step = at(0x10).unwrap_or_default();
        match at(4) {
            None => Self::Away,
            // So it also is before the first step, still without a list.
            Some(0) if at(0x67c) == Some(0) && at(0x618) == Some(0) => Self::Away,
            Some(0) => Self::Goes(6),
            Some(1) => Self::Comes(step),
            // Something is given. It goes right after.
            Some(13) => Self::Goes(1),
            Some(3) => Self::Goes(step),
            Some(_) => Self::Rests,
        }
    }

    /// How far to the right the page is, of the width of the screen.
    fn shift(self) -> f32 {
        // As measured on the upper screen, 400 wide.
        const COMES: [f32; 9] = [298., 298., 243., 193., 148., 108., 73., 43., 18.];
        let from_left = match self {
            Self::Away | Self::Rests => 0.,
            Self::Comes(step) => COMES.get(step as usize).copied().unwrap_or(0.),
            // It is some wider than the screen.
            Self::Goes(step) => (22. - 80. * step.saturating_sub(2) as f32).min(0.),
        };
        from_left / 400.
    }
}

/// In the tavern the page slides over the scene, in from the right and out to
/// the left. Ours goes along, and covers it all the way.
#[derive(Default)]
pub struct Journal {
    page: Option<View>,
    /// The screen can show what the memory had a tick ago.
    shown: Stage,
}

impl Journal {
    /// Keeps the page until that of the game is gone. Where it is, if there.
    pub fn settle(&mut self, view: &mut View, m: &Memory) -> Option<f32> {
        self.step(view, Stage::read(m))
    }

    fn step(&mut self, view: &mut View, now: Stage) -> Option<f32> {
        let shown = std::mem::replace(&mut self.shown, now);
        let goes = |stage: &Stage| matches!(stage, Stage::Goes(_));
        if (shown, now) == (Stage::Away, Stage::Away) {
            self.page = None;
            return None;
        }
        match view {
            View::Challenges(_) => self.page = Some(view.clone()),
            View::Actions(_) | View::Hidden if [shown, now].iter().any(goes) => {
                *view = self.page.clone()?;
            }
            _ => return None,
        }
        // The screen may be as far as the memory. Cover the page either way.
        let comes = matches!(now, Stage::Comes(_));
        Some(if comes { now } else { shown }.shift())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub client: String,
    pub reward: String,
    pub half_stars: u16,
    pub task: String,
    pub body: Vec<Vec<(String, bool)>>,
    pub tally: String,
    pub brief: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Challenges {
    pub rows: Vec<QuestRow>,
    pub main: bool,
    pub switching: bool,
    pub total: usize,
    pub row: usize,
    pub start: usize,
    pub sort: Option<usize>,
    pub help: [String; 2],
    pub keys: Vec<Action>,
    pub sheet: Sheet,
}

// These are live, substituted text runs. A quest can change the request or
// complete a step without changing its title or the controller row.
fn lines(m: &Memory, at: u32) -> Option<Vec<Vec<(String, bool)>>> {
    let desc = ptr(m, at)?;
    let data = ptr(m, desc)?;
    let n = m.plain_read32(desc + 8)?;
    if !(1..=1024).contains(&n) {
        return None;
    }
    let mut marked = false;
    let mut out = vec![Vec::new()];
    let mut bytes = Vec::new();
    let flush = |line: &mut Vec<(String, bool)>, bytes: &mut Vec<u8>, red| {
        if bytes.is_empty() {
            return;
        }
        let decoded = encoding_rs::SHIFT_JIS.decode_without_bom_handling(bytes).0;
        let text = decoded
            .chars()
            .map(|c| m.text_codec.character(c))
            .map(|c| match c {
                '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap(),
                '　' => ' ',
                '−' => '-',
                _ => c,
            })
            .collect();
        line.push((text, red));
        bytes.clear();
    };
    let mut i = 0;
    while i < n {
        let code = half(m, data + 32 * i)?;
        i += 1;
        match code {
            0xf801 => {
                flush(out.last_mut()?, &mut bytes, marked);
                out.push(Vec::new())
            }
            0xf804 if i < n => {
                flush(out.last_mut()?, &mut bytes, marked);
                marked = half(m, data + 32 * i)? == 5;
                i += 1
            }
            0xffff | 0xf802 => break,
            0x20..=0x7e => bytes.push(code as u8),
            0x8100..=0xf7ff => bytes.extend(code.to_be_bytes()),
            _ => (),
        }
    }
    flush(out.last_mut()?, &mut bytes, marked);
    while out.last().is_some_and(Vec::is_empty) {
        out.pop();
    }
    Some(out)
}
fn status(main: bool, taken: bool, delivery: bool, flags: u32) -> &'static str {
    if flags & 8 != 0 {
        "Done"
    } else if main && flags & 0x40 != 0 {
        "On Hold"
    } else if main && flags & 2 != 0 {
        "Active"
    } else if taken {
        "Taken"
    } else if delivery {
        "Delivery"
    } else {
        ""
    }
}
// Progress belongs to the currently accepted hunt. The counter survives
// abandonment and the next selection can already be a different request.
fn hunt_progress(id: u16, accepted: u16, count: u16) -> u16 {
    if accepted == id {
        count
    } else {
        0
    }
}

// Consumables, equipment and valuables use separate ID ranges in table 8.
fn item_name(m: &Memory, id: u32) -> Option<String> {
    if let Some(at) = crate::addons::item(m, id.try_into().ok()?) {
        return string(m, at, 32);
    }
    let (section, first, stride, check) = match id {
        1..=60 => (1, 1, 128, 96),
        61..=830 => (2, 61, 168, 80),
        831..=950 => (0, 831, 88, 80),
        _ => return None,
    };
    let (base, n) = table(m, 8, section, stride)?;
    if id - first >= n {
        return None;
    }
    let record = base + (id - first) * stride;
    if u32::from(half(m, record + check)?) != id {
        return None;
    }
    string(m, record, 32)
}

// The journal can mark several deliverable quests without a Give action.
fn delivery_progress(m: &Memory, s: u32, at: u32) -> Option<(u32, u16, u16)> {
    let id = u32::from(half(m, at + 366)?);
    let need = half(m, at + 368)?;
    if half(m, at + 364)? != 1 || need == 0 {
        return None;
    }
    let bank = match id {
        1..=60 => 0x9964 + 2 * (id - 1),
        831..=950 => 0x9874 + 2 * (id - 831),
        _ => return None,
    };
    let have = half(m, s + bank)?;
    Some((id, have, need))
}

fn reward(m: &Memory, at: u32, repeat: bool) -> Option<String> {
    let r = at
        + if repeat && half(m, at + 352)? != 0 {
            352
        } else {
            340
        };
    let id = u32::from(half(m, r + 2)?);
    let qty = half(m, r + 4)?;
    match half(m, r)? {
        3 => Some(format!("{qty} Macca")),
        1 => Some(format!("{} x{qty}", item_name(m, id)?)),
        4 => {
            // Sets are zero-based indices, including Recovery Set A.
            let (p, n) = table(m, 28, 1, 80)?;
            if id >= n {
                return None;
            }
            string(m, p + 80 * id, 48)
        }
        _ => None,
    }
}
impl Challenges {
    pub fn read(m: &Memory) -> Option<Self> {
        let q = ptr(m, 0x43dd50)?;
        let s = ptr(m, 0x43e2ac)?;
        let root = ptr(m, 0x43da2c)?;
        let phase = m.plain_read32(q + 4)?;
        let switching = matches!(phase, 4 | 5);
        // Over the menu the list is there as soon as it begins to come in.
        let opening = phase == 1
            && match ptr(m, 0x43da90) {
                Some(c) => matches!(m.plain_read32(c + 0x18), Some(35 | 36)),
                // The story popup is of a main quest.
                None => m.plain_read32(q + 0x10)? > 1 && m.plain_read32(q + 0x5c4)? != 1,
            };
        // The story popup retains a populated list cursor while Info and
        // Note slide. The return phase distinguishes it from the camp list.
        if switching && m.plain_read32(q + 0xc)? == 29 {
            return None;
        }
        let sort = match phase {
            2 | 4 | 5 => None,
            1 if opening => None,
            30 => {
                let z = ptr(m, 0x43dd24)?;
                let i = m.plain_read32(z + 0x7a8)?;
                if i >= 5 || m.plain_read32(z + 0x798)? != 5 {
                    return None;
                }
                Some(i as usize)
            }
            _ => return None,
        };
        // Both lists are populated even while browsing only one of them.
        // +65c changes while the cursor animates. The owner stays stable.
        let main = m.plain_read32(q + 0x5c4)? == 1;
        let (cursor, list, slot, cap) = if main {
            (q + 0x5fc, q + 0x6c4, 27, 99)
        } else {
            (q + 0x660, q + 0x78a, 28, 130)
        };
        if !matches!(m.plain_read32(cursor)?, 6 | 7) {
            return None;
        }
        let n = m.plain_read32(cursor + 28)?;
        let row = m.plain_read32(cursor + 32)?;
        let start = m.plain_read32(cursor + 36)?;
        if n > cap || row >= 10 || start.checked_add(row)? >= n {
            return None;
        }
        let (base, len) = table(m, slot, 0, 436)?;
        if len > 256 {
            return None;
        }
        let taken = half(m, s + 0xc1e4)?;
        let mut rows = Vec::new();
        let mut selected = None;
        for i in start..n.min(start + 10) {
            let id = half(m, list + 2 * i)?;
            let at = match id {
                1..=230 => (0..len)
                    .map(|r| base + 436 * r)
                    .find(|&a| half(m, a) == Some(id))?,
                351..=378 if !main => crate::addons::quest(m, id)?,
                _ => return None,
            };
            let flags = m.plain_read32(s + 0xbba4 + 4 * u32::from(id))?;
            let delivery = if main {
                None
            } else {
                delivery_progress(m, s, at)
            };
            let ready = delivery.is_some_and(|(_, have, need)| have >= need);
            if i == start + row {
                selected = Some((at, flags, delivery));
            }
            rows.push(QuestRow {
                id,
                name: string(m, at + 8, 48)?,
                // The type icon and unread tag coexist, even on the quest
                // just accepted. NEW is cleared only after moving away.
                new: flags & 32 != 0,
                icon: if main {
                    Some(32) // Its speech bubble, whatever the type.
                } else if id >= 351 {
                    Some(50) // DL
                } else {
                    crate::pages::byte(m, at + 6)
                        .filter(|v| *v < 7)
                        .map(|n| 27 + u16::from(n))
                },
                done: flags & 8 != 0,
                status: status(main, id == taken, ready, flags),
            });
        }
        let (at, flags, delivery) = selected?;
        let keys = match read_actions(m, true) {
            _ if switching || opening => Vec::new(),
            Some(View::Actions(keys)) => keys,
            _ => return None,
        };
        let brief = m.plain_read32(q + 0x5c8)? == 1;
        let task = lines(m, q + 0x5d8)?
            .iter()
            .map(|row| row.iter().map(|(s, _)| s.as_str()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        // A main quest keeps both substituted descriptions alive. A
        // challenge instead uses its second tab for the objective tally.
        let desc = if main && brief { 0x5dc } else { 0x5d4 };
        let mut body = lines(m, q + desc)?;
        let mut tally = String::new();
        if let Some((target, have, need)) = delivery {
            tally = format!("On hand   {have}    /    Required   {need}");
            if brief {
                let name = item_name(m, target)?;
                body = vec![vec![(format!("{name}   {have}/{need}"), false)]];
                if have >= need {
                    body.push(vec![]);
                    body.push(vec![("The requested items are ready.".into(), false)]);
                    let destination = if target <= 60 {
                        "Deliver to a Hunter Association or K's Tavern."
                    } else {
                        "Deliver them to K's Tavern."
                    };
                    body.push(vec![(destination.into(), false)]);
                }
            }
        } else if !main && brief && half(m, at + 364)? == 2 {
            let target = u32::from(half(m, at + 366)?);
            let need = half(m, at + 368)?;
            let (p, n) = table(m, 1, 1, 32)?;
            if target >= n {
                return None;
            }
            let name = string(m, p + target * 32, 32)?;
            let have = hunt_progress(rows[row as usize].id, taken, half(m, s + 0xc220)?);
            body = vec![vec![(format!("{name}   {have}/{need}"), false)]];
        }
        let sheet = Sheet {
            task,
            body,
            tally,
            brief,
            client: string(m, at + 184, 48)?,
            reward: reward(m, at, flags & 8 != 0).unwrap_or_default(),
            half_stars: half(m, at + 336)?.min(16),
        };
        Some(Self {
            main,
            switching,
            rows,
            sheet,
            row: row as usize,
            start: start as usize,
            total: n as usize,
            sort,
            keys,
            help: if opening {
                Default::default() // It still has that of the menu.
            } else {
                [string(m, root + 0x4d0, 64)?, string(m, root + 0x510, 64)?]
            },
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> View {
        View::Challenges(Challenges {
            main: false,
            switching: false,
            rows: Vec::new(),
            row: 0,
            start: 0,
            total: 0,
            sort: None,
            help: Default::default(),
            keys: Vec::new(),
            sheet: Sheet {
                client: String::new(),
                reward: String::new(),
                half_stars: 0,
                task: String::new(),
                body: Vec::new(),
                tally: String::new(),
                brief: false,
            },
        })
    }

    #[test]
    fn the_page_over_the_tavern_goes_along_with_that_of_the_game() {
        use Stage::*;
        let mut journal = Journal::default();
        let mut step = |view: View, now| {
            let mut view = view;
            let at = journal.step(&mut view, now).map(|at| (at * 400.).round());
            (at, view == page())
        };
        assert_eq!(step(View::Hidden, Comes(1)), (None, false));
        assert_eq!(step(page(), Comes(2)), (Some(243.), true));
        assert_eq!(step(page(), Comes(8)), (Some(18.), true));
        assert_eq!(step(page(), Comes(9)), (Some(0.), true));
        assert_eq!(step(page(), Rests), (Some(0.), true));
        // It stays for as long as the other can be seen.
        assert_eq!(step(View::Hidden, Goes(1)), (Some(0.), true));
        assert_eq!(step(View::Hidden, Goes(5)), (Some(0.), true));
        assert_eq!(step(View::Hidden, Goes(6)), (Some(-218.), true));
        assert_eq!(step(View::Hidden, Away), (Some(-298.), true));
        assert_eq!(step(View::Hidden, Away), (None, false));
        // The popup of the story is not ours.
        assert_eq!(step(View::Hidden, Goes(3)), (None, false));
    }

    #[test]
    fn an_inactive_hunt_does_not_inherit_the_previous_tally() {
        assert_eq!(hunt_progress(210, 210, 3), 3);
        assert_eq!(hunt_progress(210, 0, 3), 0);
        assert_eq!(hunt_progress(105, 210, 3), 0);
    }
    #[test]
    fn repeatable_and_unread_are_independent() {
        assert_eq!(status(false, false, true, 0x3b), "Done");
        assert_eq!(status(false, false, true, 0x23), "Delivery");
        assert_eq!(status(false, true, false, 3), "Taken");
        assert_eq!(status(true, false, false, 0x23), "Active");
        assert_eq!(status(true, false, false, 0x1d), "Done");
        assert_eq!(status(true, false, false, 0x363), "On Hold");
        assert_eq!(status(true, false, false, 0x263), "On Hold");
        assert_eq!(status(false, false, false, 0x23), "");
    }
}
