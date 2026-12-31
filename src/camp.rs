//! The live Camp command hierarchy and party/stock preview share the same
//! controller. G orders the cards, S owns their current vitals and membership.
use crate::{
    game::{ptr, string, Action, View},
    pages::{byte, half, party, unit, Hero},
    stock::Stock,
};
use zakuro_core::memory::Memory;
use zakuro_gpu::Omission;

mod skills;
use skills::{field_skill, skill_window};

#[derive(Debug, Clone, PartialEq)]
pub struct Camp {
    pub members: Vec<(usize, Hero)>,
    pub escort: Option<crate::battle::Partner>,
    pub stock: Stock,
    pub alignment: Option<i16>,
    pub relics_empty: bool,
    pub loadout: Vec<Option<crate::shop::Item>>,
    pub reserves: Vec<Option<Hero>>,
    pub labels: Vec<String>,
    pub row: usize,
    pub help: String,
    pub parent: &'static str,
    pub macca: u32,
    pub keys: Vec<Action>,
}
// The section records the previous task, even after Skill has closed.
// The active rail at +98 changes back to 1 before the next selection.
// Root and Equip can both have five or seven entries, with Equip selected.
fn command_section(rail: u8, section: u32) -> u32 {
    if rail == 1 {
        0
    } else {
        section
    }
}

/// The label and the figures of the macca the game shows as Camp opens. Other things on
/// their sheets lie elsewhere.
const LABEL: Omission = Omission {
    picture: 0xa66c_6dd4_5468_379e,
    rows: [1., 20.5],
};
const FIGURES: Omission = Omission {
    picture: 0x8dfe_fdfb_5d0c_c864,
    rows: [1., 20.5],
};

/// The game puts the upper half of a page away well before Camp is ready to
/// follow it. The page stays whole until then.
#[derive(Default)]
pub struct Closing {
    page: Option<View>,
    since: Option<u64>,
}

impl Closing {
    /// Ticks after which the view is taken as it is.
    const LATEST: u64 = 40;

    /// Whether the picture before is to stay on show.
    pub fn settle(&mut self, view: &mut View, m: &Memory, tick: u64) -> bool {
        let camp = ptr(m, 0x43da90);
        let modes = camp.and_then(|c| Some([m.plain_read32(c + 0x18)?, m.plain_read32(c + 0x20)?]));
        // Mido has no commands to wait for. There Status slides out.
        let slides = ptr(m, 0x43dd68).is_some();
        self.step(view, modes, slides, tick)
    }

    fn step(&mut self, view: &mut View, modes: Option<[u32; 2]>, slides: bool, tick: u64) -> bool {
        // On the way back (5, 1, 2) to the commands of Camp (6). Status first
        // loses its keys, as it also does from one tab to another.
        let leaving = match modes {
            Some([1 | 2 | 5, 6]) => true,
            Some([20, 6]) => {
                self.page.is_some()
                    && matches!(view, View::Status(s) if s.tag == "status_transition" && s.turn.is_none())
            }
            _ => false,
        };
        if leaving {
            if let Some(page) = &self.page {
                let since = *self.since.get_or_insert(tick);
                let age = tick.saturating_sub(since);
                if age <= Self::LATEST {
                    if let (true, View::Status(sheet)) = (slides, page) {
                        *view = View::RosterExit {
                            sheet: sheet.clone(),
                            age: age as u8,
                        };
                        return false;
                    }
                    *view = page.clone();
                    return true;
                }
            }
        }
        self.since = None;
        self.page = match view {
            View::Skills(s) if !s.keys.is_empty() => Some(view.clone()),
            View::Shop(s) if s.equipment && !s.keys.is_empty() => Some(view.clone()),
            View::Status(s) if modes.is_some() && !s.keys.is_empty() => Some(view.clone()),
            _ => None,
        };
        false
    }
}

/// How much of a page goes when another of the menu follows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parting {
    Whole,
    /// The list of items has the heading of its command.
    BelowHeading,
}

/// Whether the page on show is on its way out. The game begins that with the
/// button, long before the page that follows is there.
pub fn parting(view: &View, m: &Memory) -> Option<Parting> {
    let c = ptr(m, 0x43da90)?;
    let phase = |task| m.plain_read32(ptr(m, task)? + 4);
    let modes = [0x18, 0x20, 0x24].map(|at| m.plain_read32(c + at).unwrap_or_default());
    let apps = ptr(m, 0x43dc88).and_then(|u| m.plain_read32(u + 8));
    if matches!(view, View::Status(s) if matches!(s.content, crate::status::Content::Roster { .. }))
    {
        let grid = m.plain_read32(ptr(m, 0x43dcf0)? + 0x1c)?;
        let tab = byte(m, ptr(m, 0x44e190)? + 0x3fc)?;
        return folds(modes, grid, tab).then_some(Parting::Whole);
    }
    leaves(view, modes, phase(0x43dd50), apps)
}

/// Status, Summon and Delete put their cards away (21, 23) before the menu
/// hears of it. From one tab to another they do as well.
fn folds([mode, next, _]: [u32; 3], grid: u32, tab: u8) -> bool {
    match mode {
        20 | 24 | 25 => tab == 0 && matches!(grid, 21 | 23),
        1 | 2 | 5 => next == 6,
        _ => false,
    }
}

fn leaves(
    view: &View,
    [mode, next, last]: [u32; 3],
    journal: Option<u32>,
    apps: Option<u32>,
) -> Option<Parting> {
    // 4 goes on from the commands, and 5, 1, 2 back to them. By way of 3
    // only the row of commands changes.
    let slides = matches!(mode, 1 | 2 | 4 | 5) && last != 3;
    let items = |mode| matches!(mode, 10 | 12 | 13);
    let goes = match view {
        View::Camp(v) if v.targeting() || v.stock.sort.is_some() => false,
        // Status, Summon, Mido, Apps, both journals, and the two of files.
        View::Camp(_) => slides || matches!(mode, 18 | 22 | 27 | 28 | 34..=36 | 46 | 47),
        // 11 and 15 have whom it is used on, and that may not be read yet.
        View::Inventory(v) => v.sort.is_none() && (slides && !items(next) || mode == 11),
        // All and Have are two tabs of a page.
        View::Skills(v) => v.sort.is_none() && (slides && !matches!(next, 14 | 21) || mode == 15),
        View::Shop(v) => v.equipment && v.menu.is_none() && slides && next != 26,
        View::PlayLog(_) => slides && next != 44,
        View::Challenges(v) => {
            v.sort.is_none() && (slides || matches!((mode, journal), (35 | 36, Some(0 | 3))))
        }
        View::Apps(v) => slides || mode == 34 && !v.speaking && apps == Some(7),
        _ => false,
    };
    let list = match view {
        View::Camp(_) => items(next),
        View::Inventory(_) => next == 6,
        _ => false,
    };
    goes.then_some(if list {
        Parting::BelowHeading
    } else {
        Parting::Whole
    })
}

/// Whether the page on show has only begun to come in.
pub fn arriving(view: &View, m: &Memory) -> bool {
    let mode = ptr(m, 0x43da90).and_then(|c| m.plain_read32(c + 0x18));
    match view {
        View::Inventory(_) | View::Skills(_) | View::Shop(_) => mode == Some(4),
        View::Challenges(_) => ptr(m, 0x43dd50).and_then(|q| m.plain_read32(q + 4)) == Some(1),
        View::Apps(v) => v.mode == 0,
        _ => false,
    }
}

/// Sprites the upper screen goes without. Our menu has macca of its own, and
/// with the game's there would be two.
pub fn omitted(m: &Memory) -> &'static [Omission] {
    const MACCA: &[Omission] = &[LABEL, FIGURES];
    if open(m) {
        MACCA
    } else {
        &[]
    }
}

pub fn open(m: &Memory) -> bool {
    ptr(m, 0x43da90).is_some()
}

// The parent is a row of the root. Equip is the fourth, but the third until
// Stock unlocks. Stock has that row later, with two commands.
fn equip_parent(parent: u32, count: u32) -> bool {
    parent == 3 || (parent, count) == (2, 5)
}

fn commands(
    section: u32,
    parent: u32,
    count: u32,
) -> Option<(&'static str, &'static [&'static str])> {
    // Closing Stock Sort leaves its task number in the section field
    // until another command is opened. The cursor is already on the root.
    let section = if section == 42 { 0 } else { section };
    Some(match (section, parent, count) {
        (0 | 3 | 5 | 20, _, 8) => (
            "Camp",
            &[
                "Skill",
                "Item",
                "Stock",
                "Equip",
                "Status",
                "Quest",
                "Mido",
                "Burroughs",
            ],
        ),
        (0 | 20, _, 7) | (3, 1 | 2 | 4..=6, 7) => (
            "Camp",
            &[
                "Skill",
                "Item",
                "Stock",
                "Equip",
                "Status",
                "Quest",
                "Burroughs",
            ],
        ),
        // Quest unlocks before Stock.
        (0, _, 6) => (
            "Camp",
            &["Skill", "Item", "Equip", "Status", "Quest", "Burroughs"],
        ),
        (0, _, 5) => ("Camp", &["Skill", "Item", "Equip", "Status", "Burroughs"]),
        (3 | 5, 2 | 3, 5) => (
            "Equip",
            &["Sword", "Head", "Upper Body", "Lower Body", "Accessory"],
        ),
        (3 | 5, 3, 7) => ("Equip", &crate::shop::GEAR),
        (3 | 5, 4 | 5, 2) => ("Quest", &["Main", "Challenge"]),
        (3 | 5, 1, 3) => ("Item", &["Expendable", "Relic", "Valuable"]),
        (3 | 20 | 24 | 25, 2, 2) => ("Stock", &["Summon", "Delete"]),
        // The section is the preceding task. App and StreetPass return
        // directly to the selected row, without reopening the root.
        (3 | 5 | 34 | 52, 7, 5) => (
            "Burroughs",
            &["Save", "Load", "App", "StreetPass", "Play Log"],
        ),
        (3 | 5 | 34, 5..=7, 4) => ("Burroughs", &["Save", "Load", "App", "Play Log"]),
        (3 | 5, 4..=7, 3) => ("Burroughs", &["Save", "Load", "Play Log"]),
        _ => return None,
    })
}
// The guest rejects A without opening a list when this bank is empty.
// The list cursor and its count are only refreshed after a successful open.
const RELIC_QTY: u32 = 0x9fe0;
const RELIC_CAPACITY: u32 = 200;
fn relics_empty(mut read: impl FnMut(u32) -> Option<u32>) -> bool {
    // Each word covers two u16 quantities. Unknown memory must not disable a command.
    (0..RELIC_CAPACITY / 2).all(|i| read(RELIC_QTY + 4 * i) == Some(0))
}

impl Camp {
    pub fn empty_relic_selected(&self) -> bool {
        self.relics_empty && self.labels.get(self.row).is_some_and(|s| s == "Relic")
    }

    /// Whom to use it on, while that page comes in after the list.
    pub fn target_opening(&self) -> bool {
        self.targeting() && self.stock.phase == 0
    }

    pub fn targeting(&self) -> bool {
        matches!(self.parent, "Use skill" | "Use item")
    }

    pub fn tag(&self) -> (&'static str, usize) {
        if let Some(row) = self.stock.sort {
            return ("stock_sort", row);
        }
        let selected = self.stock.selected.map_or(self.row, |x| x.index());
        match self.parent {
            "Burroughs" => ("burroughs", self.row),
            "Quest" => ("camp_quest", self.row),
            "Item" => ("camp_item", self.row),
            "Equip" => ("camp_equip", self.row),
            "Stock" => ("camp_stock", self.row),
            "Summon" => ("summon", selected),
            "Use item" => ("recipient", selected),
            "Use skill" => ("skill_recipient", selected),
            _ => ("camp", self.row),
        }
    }
    pub fn read(m: &Memory) -> Option<View> {
        let c = ptr(m, 0x43da90)?;
        let mode = m.plain_read32(c + 0x18)?;
        // The byte three places after the parent is the child cursor.
        // Reading the whole word loses the command rail on its second row.
        let parent_id = u32::from(byte(m, c + 0x9c)?);
        let section = m.plain_read32(c + 0x24)?;
        let equip = equip_parent(parent_id, m.plain_read32(c + 0x6c)?);
        let root = ptr(m, 0x43da2c)?;
        // Returning from Have, the old All/Back strip outlives the sheet.
        if (mode, section) == (4, 21) && m.plain_read32(c + 0x20)? == 14 {
            return Skills::read(m, c, ptr(m, 0x43e2ac)?, root, mode).map(View::Skills);
        }
        if equip && matches!((mode, section), (4, 6) | (5 | 40, 26)) {
            let mut gear = crate::shop::Shop::equipment(m, c, false)?;
            gear.tag = "equipment_transition";
            gear.keys.clear();
            return Some(View::Shop(gear));
        }
        // A list is in place as soon as its page begins to come in.
        // That goes for the way back from whom it is used on, too.
        if mode == 4 && matches!(section, 6 | 11 | 15) {
            return match m.plain_read32(c + 0x20)? {
                10 | 12 | 13 if parent_id == 1 => {
                    Inventory::read(m, c, ptr(m, 0x43e2ac)?).map(View::Inventory)
                }
                14 => Skills::read(m, c, ptr(m, 0x43e2ac)?, root, mode).map(View::Skills),
                _ => None,
            };
        }
        if !matches!(
            mode,
            6 | 10 | 11 | 12 | 13 | 14 | 15 | 21 | 24 | 26 | 41 | 42
        ) || ptr(m, 0x44de2c).is_some()
        {
            return None;
        }
        if equip && (mode == 26 || mode == 41 && section == 26) {
            return crate::shop::Shop::equipment(m, c, mode == 41).map(View::Shop);
        }
        if parent_id == 1
            && (matches!(mode, 10 | 12 | 13) || mode == 41 && matches!(section, 10 | 12 | 13))
        {
            return Inventory::read(m, c, ptr(m, 0x43e2ac)?).map(View::Inventory);
        }
        if matches!(mode, 14 | 21 | 41) {
            return Skills::read(m, c, ptr(m, 0x43e2ac)?, root, mode).map(View::Skills);
        }
        let strip = byte(m, root + 0x10)?;
        if strip != 2 && !(matches!(mode, 6 | 42) && strip == 1) && !matches!(mode, 11 | 15) {
            return None;
        }
        let s = ptr(m, 0x43e2ac)?;
        let g = ptr(m, 0x43dcf0)?;
        let stock = Stock::read(g, s, ptr(m, 0x43dd24), mode, |a| m.plain_read32(a))?;
        // The lower screen has the menu by now, as it opens and on the way
        // back from a page of it or from the apps.
        let entering = section == 0 && strip == 1;
        if mode == 6 && stock.phase == 0 && !matches!(section, 5 | 34) && !entering {
            return None;
        }
        let (parent, labels, row) = match (mode, section) {
            (6, section) | (42, section @ 6) => {
                let (name, labels) = commands(
                    if mode == 42 {
                        0
                    } else {
                        command_section(byte(m, c + 0x98)?, section)
                    },
                    parent_id,
                    m.plain_read32(c + 0x6c)?,
                )?;
                let row = m.plain_read32(c + 0x7c)? as usize;
                if row >= labels.len() {
                    return None;
                }
                (
                    name,
                    labels.iter().map(|v| v.to_string()).collect::<Vec<_>>(),
                    row,
                )
            }
            (24, 22) => ("Summon", vec![], 0),
            (11, 5) => ("Use item", vec![], 0),
            (15, 5) => ("Use skill", vec![], 0),
            _ => return None,
        };
        let mut help = string(m, root + 0x4d0, 64)?;
        let extra = string(m, root + 0x510, 64)?;
        if !extra.is_empty() {
            help.push('\n');
            help.push_str(&extra);
        }
        // While the sort grid opens, the guest retains the previous
        // command description until it publishes the new button strip.
        if stock.sort.is_some() && strip != 2 {
            help.clear();
        }
        if mode == 11 && stock.sort.is_none() {
            if let Some(items) = Inventory::read(m, c, s) {
                help = items.help;
            }
        }
        if mode == 15 && stock.sort.is_none() {
            let (start, row, _, _) = skill_window(|offset| m.plain_read32(c + offset))?;
            // What it does, then whom it reaches, as on the lower screen.
            let FieldSkill { entry, .. } = field_skill(m, c, s, start + row)?;
            help = crate::battle::skill_help(m, entry.id?).unwrap_or_default();
        }
        if help.is_empty() && mode == 6 && section != 42 {
            return None;
        }
        // Those to use it on have theirs from the start.
        let opening = matches!(mode, 11 | 15) && stock.phase == 0;
        let keys = if !opening
            && (matches!(stock.phase, 0 | 19 | 20) || matches!(mode, 11 | 15 | 42) && strip != 2)
        {
            Vec::new()
        } else {
            match crate::game::read_actions(m, mode == 6 || opening) {
                Some(View::Actions(a)) => a,
                _ => Vec::new(),
            }
        };
        let mut reserves = Vec::with_capacity(stock.capacity);
        for id in &stock.order {
            reserves.push(id.and_then(|i| unit(m, s, i)));
        }
        let members = party(m)?;
        // When browsing a unit the two global text buffers retain the
        // previous submenu or sort description. Use the selected record.
        if mode == 24 && stock.sort.is_none() && keys.iter().any(|a| a.1 == "Profile") {
            let unit = match stock.selected {
                Some(crate::stock::Cell::Stock(i)) => reserves.get(i).and_then(Option::as_ref),
                Some(crate::stock::Cell::Party(i)) => {
                    members.iter().find(|(pos, _)| *pos == i).map(|v| &v.1)
                }
                _ => None,
            };
            help = unit.map_or_else(String::new, |h| {
                format!(
                    "{}    Lv.{}\nHP  {}/{}       MP  {}/{}",
                    h.name, h.level, h.hp, h.max_hp, h.mp, h.max_mp
                )
            });
        }
        let relics_empty = parent == "Item" && relics_empty(|offset| m.plain_read32(s + offset));
        Some(View::Camp(Self {
            // Signed value tested by the game's alignment query at 0x24734c.
            alignment: half(m, s + 0x104).map(|n| n as i16),
            relics_empty,
            members,
            escort: crate::battle::Partner::escort(m, s),
            stock,
            reserves,
            loadout: if parent == "Equip" {
                crate::shop::slots(labels.len())?
                    .iter()
                    .map(|&k| crate::shop::Item::equipped(m, s, k))
                    .collect()
            } else {
                vec![]
            },
            labels,
            row,
            help,
            parent,
            macca: m.plain_read32(s + 0x8c)?,
            keys,
        }))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_page_goes_when_the_game_leaves_it() {
        use crate::ui::camp::tests as fixtures;
        let menu = View::Camp(fixtures::menu_fixture());
        let goes = |view: &View, modes| leaves(view, modes, None, None);
        let whole = Some(Parting::Whole);
        // At rest, between rows of commands, and with a box over it.
        assert_eq!(goes(&menu, [6, 6, 6]), None);
        assert_eq!(goes(&menu, [3, 6, 6]), None);
        assert_eq!(goes(&menu, [5, 6, 3]), None);
        // Items keep the heading of the menu.
        assert_eq!(goes(&menu, [4, 14, 6]), whole);
        assert_eq!(goes(&menu, [4, 10, 6]), Some(Parting::BelowHeading));
        for mode in [18, 22, 28, 34, 35, 36, 46, 47] {
            assert_eq!(goes(&menu, [mode, 6, 6]), whole, "{mode}");
        }
        let items = View::Inventory(fixtures::inventory_fixture());
        assert_eq!(goes(&items, [5, 6, 10]), Some(Parting::BelowHeading));
        // On to whom it is used on, and from there the list comes in again.
        assert_eq!(goes(&items, [5, 11, 10]), whole);
        assert_eq!(goes(&items, [11, 11, 5]), whole);
        for modes in [[10, 10, 6], [5, 12, 10], [40, 10, 10], [4, 10, 11]] {
            assert_eq!(goes(&items, modes), None, "{modes:?}");
        }
        let skills = View::Skills(Default::default());
        assert_eq!(goes(&skills, [5, 6, 14]), whole);
        assert_eq!(goes(&skills, [5, 21, 14]), None);
        assert_eq!(goes(&skills, [15, 15, 5]), whole);
        assert_eq!(goes(&skills, [4, 14, 15]), None);
    }
    #[test]
    fn a_page_stays_whole_until_camp_is_back() {
        let page = |keys: usize| {
            View::Skills(Skills {
                keys: vec![Action(zakuro_core::services::hid::PadState::B, "Back"); keys],
                ..Default::default()
            })
        };
        let mut c = Closing::default();
        let mut at = |modes, mut view: View, tick| {
            let kept = c.step(&mut view, modes, false, tick);
            (kept, view)
        };
        assert_eq!(at(Some([14, 14]), page(1), 1), (false, page(1)));
        // Its keys go first, and then the page.
        for (tick, mode) in [(2, 5), (3, 5), (4, 1), (5, 2)] {
            assert_eq!(at(Some([mode, 6]), page(0), tick), (true, page(1)));
        }
        assert_eq!(at(Some([2, 6]), View::Hidden, 6), (true, page(1)));
        assert_eq!(at(Some([6, 6]), View::Hidden, 7), (false, View::Hidden));
        // Nothing is kept on the way in, on to another page, or for too long.
        assert_eq!(at(Some([4, 14]), View::Hidden, 8), (false, View::Hidden));
        assert_eq!(at(Some([14, 14]), page(1), 9), (false, page(1)));
        assert_eq!(at(Some([4, 21]), page(0), 10), (false, page(0)));
        assert_eq!(at(Some([14, 14]), page(1), 11), (false, page(1)));
        assert_eq!(at(Some([5, 6]), page(0), 12), (true, page(1)));
        assert_eq!(at(Some([5, 6]), page(0), 53), (false, page(0)));
        assert_eq!(at(None, View::Hidden, 54), (false, View::Hidden));
    }
    #[test]
    fn a_tab_of_status_is_not_taken_for_the_way_back() {
        use crate::status::{Content, Status, Turn};
        let page = |tag, turn: Option<Turn>| {
            View::Status(Status {
                tag,
                name: "Flynn".into(),
                keys: match tag {
                    "status" => vec![Action(zakuro_core::services::hid::PadState::R, "Skill")],
                    _ => vec![],
                },
                help: Default::default(),
                row: 0,
                content: Content::Equipment(vec![]),
                turn,
            })
        };
        let turn = Turn {
            back: false,
            to: None,
        };
        let mut c = Closing::default();
        let at = Some([20, 6]);
        assert!(!c.step(&mut page("status", None), at, false, 1));
        let mut leaving = page("status_transition", None);
        assert!(c.step(&mut leaving, at, false, 2));
        assert!(leaving == page("status", None));
        assert!(!c.step(&mut page("status", None), at, false, 3));
        let mut turning = page("status_transition", Some(turn));
        assert!(!c.step(&mut turning, at, false, 4));
        assert!(matches!(turning, View::Status(s) if s.turn.is_some()));
        // Back at Mido it goes a tick at a time, and nothing stays on show.
        c.step(&mut page("status", None), at, true, 10);
        for (tick, mode) in [(11, 20), (12, 20), (21, 2)] {
            let mut view = page("status_transition", None);
            assert!(!c.step(&mut view, Some([mode, 6]), true, tick));
            assert!(matches!(view, View::RosterExit { sheet, age }
                if sheet.plain() && u64::from(age) == tick - 11));
        }
    }
    #[test]
    fn the_stock_begins_to_leave_with_its_cards() {
        for mode in [20, 24, 25] {
            let at = [mode, 6, mode - 2];
            // It opens (0), waits for a button (8), and is sorted (15).
            for grid in [0, 4, 8, 15] {
                assert!(!folds(at, grid, 0));
            }
            assert!(folds(at, 21, 0) && folds(at, 23, 0));
            // The profile takes the place of the cards.
            assert!(!folds(at, 21, 5));
            assert!(folds([2, 6, mode], 1, 0));
        }
        assert!(!folds([6, 6, 24], 1, 0));
    }
    #[test]
    fn empty_relic_hint_requires_the_entire_quantity_bank() {
        assert!(relics_empty(|offset| (0x9fe0..0xa170)
            .contains(&offset)
            .then_some(0)));
        for (offset, value) in [(0x9fe0, Some(1)), (0xa16c, Some(1 << 16)), (0xa000, None)] {
            assert!(!relics_empty(|at| if at == offset {
                value
            } else {
                Some(0)
            }));
        }
    }
    #[test]
    fn field_skill_scroll_reaches_the_last_record_and_wraps() {
        let window = |values: [u32; 4]| {
            skill_window(|offset| values.get(((offset - 0x1f4) / 4) as usize).copied())
        };
        assert_eq!(window([10, 10, 0, 0]), Some((0, 0, 10, 10)));
        assert_eq!(window([11, 14, 9, 2]), Some((2, 9, 11, 14)));
        assert_eq!(window([11, 14, 10, 3]), Some((3, 10, 11, 14)));
        assert_eq!(window([11, 14, 0, 0]), Some((0, 0, 11, 14)));
        for bad in [
            [0, 14, 0, 0],
            [11, 14, 11, 3],
            [11, 14, 0, 4],
            [11, 14, 0, u32::MAX],
            [12, 14, 1, 0],
            [11, 201, 0, 0],
        ] {
            assert_eq!(window(bad), None);
        }
    }
    #[test]
    fn field_cures_follow_stock_and_current_conditions() {
        let mut group = Patients::default();
        assert!(!group.accepts(true, false, 0));
        assert!(!group.accepts(true, false, 1));
        assert!(group.accepts(false, false, 0)); // Estoma Sword
        group.conditions = 0x200;
        assert!(group.accepts(false, false, 21)); // Sick alone, Posumudi
        assert!(group.accepts(false, false, 9));
        assert!(group.accepts(true, false, 12)); // Salvation with full HP
        group.conditions = 0x20;
        assert!(!group.accepts(false, false, 9));
        assert!(group.accepts(false, false, 21));
        group.conditions = 0;
        group.spent = true;
        assert!(!group.accepts(false, false, 21));
        assert!(group.accepts(true, true, 0));
        group.fallen = true;
        assert!(group.accepts(true, false, 1));
        assert!(!group.accepts(true, false, 0));
    }

    #[test]
    fn sort_return_uses_the_unlocked_camp_rail_even_with_a_stale_parent() {
        for count in [5, 7, 8] {
            assert_eq!(commands(42, 3, count), commands(0, 0, count));
        }
    }

    #[test]
    fn root_rail_wins_over_a_closed_skill_or_equip_task() {
        for section in [3, 5] {
            for count in [5, 7, 8] {
                for cursor in 0..count {
                    assert_eq!(
                        commands(command_section(1, section), cursor, count),
                        commands(0, 0, count)
                    );
                }
            }
            for count in [5, 7] {
                assert_eq!(
                    commands(command_section(5, section), 3, count).unwrap().0,
                    "Equip"
                );
            }
        }
    }

    #[test]
    fn equip_opens_from_the_short_root_before_stock_unlocks() {
        let root = commands(0, 2, 5).unwrap().1;
        assert_eq!(root[2], "Equip");
        for section in [3, 5] {
            assert_eq!(commands(section, 2, 5).unwrap().0, "Equip");
            assert_eq!(commands(section, 2, 5), commands(section, 3, 5));
            assert_eq!(commands(command_section(1, section), 2, 5).unwrap().1, root);
        }
        assert!(equip_parent(2, 5));
        for count in [5, 7] {
            assert!(equip_parent(3, count));
        }
        // The same row is Stock in the longer roots.
        for count in [2, 7, 8] {
            assert!(!equip_parent(2, count));
        }
        assert_eq!(commands(3, 2, 2).unwrap().0, "Stock");
    }

    #[test]
    fn quest_unlocks_before_stock_and_moves_burroughs() {
        let root = commands(0, 0, 6).unwrap().1;
        assert_eq!(
            root,
            ["Skill", "Item", "Equip", "Status", "Quest", "Burroughs"]
        );
        for section in [3, 5] {
            // Each child opens from the row that its name has in this root.
            for (row, count) in [(1, 3), (2, 5), (4, 2), (5, 3), (5, 4)] {
                assert_eq!(commands(section, row, count).unwrap().0, root[row as usize]);
            }
            for cursor in 0..6 {
                assert_eq!(
                    commands(command_section(1, section), cursor, 6).unwrap().1,
                    root
                );
            }
        }
        assert_eq!(commands(42, 5, 6).unwrap().1, root);
    }

    #[test]
    fn equip_slots_and_return_to_camp() {
        assert_eq!(commands(3, 3, 5).unwrap().1[1], "Head");
        assert_eq!(commands(5, 3, 5).unwrap().0, "Equip");
        assert_eq!(commands(3, 3, 8).unwrap().1[3], "Equip");
        assert_eq!(commands(20, 4, 8).unwrap().1[4], "Status");
        assert_eq!(commands(20, 2, 2).unwrap().1[1], "Delete");
        assert_eq!(commands(25, 2, 2), commands(3, 2, 2));
        for n in [5, 7] {
            let labels = commands(3, 3, n).unwrap().1;
            for (&label, &slot) in labels.iter().zip(crate::shop::slots(n as usize).unwrap()) {
                assert_eq!(label, crate::shop::GEAR[slot]);
            }
        }
    }
    #[test]
    fn equipment_shows_gun_coverage_and_ammo_attribute() {
        assert_eq!(gun_range(1, 0x11), Some(("All", "1".into())));
        assert_eq!(gun_range(0, 0x11), Some(("Single", "1".into())));
        assert_eq!(gun_range(6, 0x42), Some(("Multi", "2~4".into())));
        assert_eq!(weapon_element(0x0010001d), Some("Gun"));
        assert_eq!(weapon_element(0x00200022), Some("Fire"));
        assert_eq!(weapon_element(88), Some("Phys"));
    }
    #[test]
    fn weapon_hit_counts_use_both_nibbles() {
        assert_eq!(hit_range(0x11).as_deref(), Some("1"));
        assert_eq!(hit_range(0x31).as_deref(), Some("1~3"));
        assert_eq!(hit_range(0x13), None);
    }
    #[test]
    fn mido_unlock_moves_burroughs_without_hiding_the_root() {
        let before = commands(0, 0, 7).unwrap().1;
        let after = commands(0, 0, 8).unwrap().1;
        assert_eq!(before[6], "Burroughs");
        assert_eq!(&after[6..], &["Mido", "Burroughs"]);
        assert_eq!(commands(3, 6, 8).unwrap().1, after);
        for row in [0, 7, 6] {
            assert_eq!(commands(5, row, 8).unwrap().1, after);
        }
        assert_eq!(commands(3, 7, 4), commands(3, 6, 4));
    }
    #[test]
    fn streetpass_moves_play_log_without_replacing_the_equipment_menu() {
        for section in [3, 5, 34, 52] {
            let (name, list) = commands(section, 7, 5).unwrap();
            assert_eq!(name, "Burroughs");
            assert_eq!(list, ["Save", "Load", "App", "StreetPass", "Play Log"]);
        }
        for section in [3, 5, 34] {
            assert_eq!(commands(section, 7, 4).unwrap().1[3], "Play Log");
        }
    }
    #[test]
    fn parent_disambiguates_three_command_children() {
        assert_eq!(commands(3, 3, 5).unwrap().0, "Equip");
        assert_eq!(commands(5, 1, 3), commands(3, 1, 3));
        assert_eq!(commands(5, 5, 2), commands(3, 5, 2));
        assert_eq!(commands(3, 1, 3).unwrap().1[0], "Expendable");
        assert_eq!(commands(3, 6, 3).unwrap().1[0], "Save");
        assert_eq!(commands(3, 2, 2).unwrap().1[0], "Summon");
        assert!(commands(3, 0, 3).is_none());
    }
}

// Weapon damage uses the high bits of the power word. The byte at
// +96 is not the ammo attribute (even FMJ has 7 there).
fn weapon_element(power: u32) -> Option<&'static str> {
    crate::battle::damage_element((power >> 20) & 31)
}

fn weapon_target(target: u8) -> Option<(&'static str, &'static str)> {
    Some(match target {
        0 => ("1 enemy", "Single"),
        1 => ("All enemies", "All"),
        6 => ("Multi-enemies", "Multi"),
        _ => return None,
    })
}

pub(crate) fn gun_range(target: u8, packed: u8) -> Option<(&'static str, String)> {
    Some((weapon_target(target)?.1, hit_range(packed)?))
}

fn hit_range(packed: u8) -> Option<String> {
    let (min, max) = (packed & 15, packed >> 4);
    if min == 0 || min > max {
        return None;
    }
    Some(if min == max {
        min.to_string()
    } else {
        format!("{min}~{max}")
    })
}
// ItemHelpMess stores the English USA descriptions as two-byte characters.
// Read the displayed template and replace the target and inventory limit.
pub(crate) fn description(m: &Memory, id: u32, record: u32) -> Option<String> {
    let file = ptr(m, 0x493830 + 15 * 16)?;
    let size = m.plain_read32(0x493834 + 15 * 16)?;
    if m.plain_read32(file + 4)? != u32::from_le_bytes(*b"MSG2")
        || m.plain_read32(file + 20)? != 32
        || id >= m.plain_read32(file + 16)?
    {
        return None;
    }
    let e = file + 32 + 16 * id;
    if m.plain_read32(e)? != id {
        return None;
    }
    let len = m.plain_read32(e + 4)?;
    let off = m.plain_read32(e + 8)?;
    if !(2..=512).contains(&len) || off.checked_add(len)? > size {
        return None;
    }
    let mut out = String::new();
    let mut idx = 0;
    let start = file.checked_add(off)?;
    let mut run = 0;
    while idx + 1 < len {
        let code = half(m, start + idx)?.swap_bytes();
        if code >= 0xf800 {
            if idx > run {
                out.push_str(&string(m, start + run, (idx - run) as usize)?);
            }
            match code {
                0xffff => break,
                0xf801 => out.push('\n'),
                0xf87d if idx + 4 <= len => {
                    idx += 2;
                    match half(m, start + idx)? {
                        0 if id <= 60 => {
                            let skill = half(m, record + 98)?;
                            if skill != 0 {
                                let flags = crate::battle::skill_flags(m, skill as u32)?;
                                out.push_str(
                                    *["1 enemy", "all enemies", "1 ally", "all allies", "self"]
                                        .get((flags >> 5) as usize)?,
                                );
                            } else if byte(m, record + 106)? & 128 != 0 {
                                out.push_str("all allies")
                            } else {
                                out.push_str("1 ally")
                            }
                        }
                        1 if id <= 60 => out.push_str(&byte(m, record + 113)?.to_string()),
                        code @ 7..=11 if (61..=830).contains(&id) => {
                            let value = byte(m, record + 97 + u32::from(code - 7))? as i8;
                            if value == 0 {
                                out.push_str("±0")
                            } else {
                                out.push_str(&format!("{value:+}"))
                            }
                        }
                        12 if (61..=830).contains(&id) => {
                            let mut effects = vec![];
                            let names = [
                                "Phys", "Gun", "Fire", "Ice", "Elec", "Force", "Light", "Dark",
                            ];
                            for (value, name) in [(0x17ce, "Resist"), (0x0832, "Weak")] {
                                for (i, element) in names.iter().enumerate() {
                                    if half(m, record + 116 + 2 * i as u32)? == value {
                                        effects.push(format!("{element}:{name}"))
                                    }
                                }
                            }
                            if effects.is_empty() {
                                return None;
                            }
                            out.push_str(&effects.join(" "));
                        }
                        13 if id == 661 => out.push_str("None"),
                        code @ 2..=6 if (61..=830).contains(&id) => {
                            // Equipment uses a separate 168-byte item record.
                            if u32::from(half(m, record + 80)?) != id {
                                return None;
                            }
                            match code {
                                2 => out.push_str(&half(m, record + 84)?.to_string()),
                                3 => out.push_str(&hit_range(byte(m, record + 88)?)?),
                                4 => out.push_str(weapon_element(m.plain_read32(record + 84)?)?),
                                5 => out.push_str(weapon_target(byte(m, record + 89)?)?.0),
                                6 => out.push_str(match byte(m, record + 91)? {
                                    0 => "None",
                                    5 => "Poison",
                                    6 => "Panic",
                                    7 => "Sleep",
                                    8 => "Bind",
                                    9 => "Sick",
                                    _ => return None,
                                }),
                                _ => return None,
                            }
                        }
                        _ => return None,
                    }
                }
                _ => return None,
            }
            run = idx + 2;
        }
        idx += 2;
    }
    Some(out.trim().to_owned())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Inventory {
    pub escort: Option<crate::battle::Partner>,
    pub dimmed: u16,
    pub list: Vec<crate::battle::Entry>,
    pub row: usize,
    pub start: usize,
    pub total: usize,
    pub title: &'static str,
    pub sort: Option<usize>,
    pub keys: Vec<Action>,
    pub help: String,
    pub macca: u32,
}
impl Inventory {
    fn read(m: &Memory, c: u32, s: u32) -> Option<Self> {
        let mode = m.plain_read32(c + 0x18)?;
        let kind = match mode {
            41 => m.plain_read32(c + 0x24)?,
            4 => m.plain_read32(c + 0x20)?,
            11 => 10,
            _ => mode,
        };
        // The three lists have independent cursors, order and quantity banks.
        let (title, cursor, order, section, stride, first, qty, capacity) = match kind {
            10 => ("Expendables", 0xb0, 0x147c, 1, 128, 1, 0x9964, 60),
            12 => (
                "Relics",
                0x114,
                0x14f4,
                3,
                60,
                951,
                RELIC_QTY,
                RELIC_CAPACITY,
            ),
            13 => ("Key Items", 0x178, 0x1cc4, 0, 88, 831, 0x9874, 120),
            _ => return None,
        };
        let n = m.plain_read32(c + cursor + 28)?;
        let start = m.plain_read32(c + cursor + 36)?;
        let row = m.plain_read32(c + cursor + 32)?;
        let visible = m.plain_read32(c + cursor + 16)?;
        if n > capacity || row >= visible || visible > 11 || start.checked_add(visible)? > n {
            return None;
        }
        let (base, count) = crate::pages::table(m, 8, section, stride)?;
        let mut list = Vec::new();
        let mut help = String::new();
        let mut dimmed = 0;
        let patients = (kind == 10).then(|| Patients::read(m, s)).flatten();
        for i in 0..visible {
            let id = u32::from(half(m, c + order + 2 * (start + i))?);
            let j = id.checked_sub(first)?;
            if j >= count.min(capacity) {
                return None;
            }
            let at = crate::addons::item(m, id.try_into().ok()?).unwrap_or(base + stride * j);
            let (check, icon) = match kind {
                10 => (96, byte(m, at + 108)? as u16),
                12 => (32, 22),
                _ => (80, if byte(m, at + 83)? == 15 { 27 } else { 23 }),
            };
            if u32::from(half(m, at + check)?) != id {
                return None;
            }
            if let Some(patients) = &patients {
                // ItemTable +109 bit 0 allows field use. Grimoire, AP
                // and incense effects are independent of missing HP/MP.
                let flags = byte(m, at + 109)?;
                if flags & 1 == 0
                    || flags & 2 != 0
                        && !patients.accepts(
                            half(m, at + 100)? != 0 || byte(m, at + 104)? != 0,
                            half(m, at + 102)? != 0 || byte(m, at + 105)? != 0,
                            byte(m, at + 106)? & 0x7f,
                        )
                {
                    dimmed |= 1 << i;
                }
            }
            let name = string(m, at, 32)?;
            let owned = half(m, s + qty + 2 * j)?;
            let detail = format!("×{owned}");
            if i == row {
                help = description(m, id, at).unwrap_or_else(|| name.clone());
            }
            list.push(crate::battle::Entry {
                rank: 0,
                name,
                detail,
                icon: Some(icon),
                id: None,
            });
        }
        let sort = if mode == 41 {
            let z = ptr(m, 0x43dd24)?;
            let i = m.plain_read32(z + 0x7a8)?;
            if m.plain_read32(z + 0x798)? != 3 || i >= 3 {
                return None;
            }
            let root = ptr(m, 0x43da2c)?;
            if byte(m, root + 0x10)? == 2 {
                help = format!(
                    "{}\n{}",
                    string(m, root + 0x4d0, 64)?,
                    string(m, root + 0x510, 64)?
                );
            } else {
                help.clear();
            }
            Some(i as usize)
        } else {
            None
        };
        let keys = match crate::game::read_actions(m, sort.is_none()) {
            Some(View::Actions(a)) if mode != 4 => a,
            _ => vec![],
        };
        Some(Self {
            escort: crate::battle::Partner::escort(m, s),
            dimmed,
            list,
            row: row as usize,
            start: start as usize,
            total: n as usize,
            title,
            sort,
            keys,
            help,
            macca: m.plain_read32(s + 0x8c)?,
        })
    }
}

// Keep the controller order, including repeated skills owned by different units.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Skills {
    /// Have uses the selected owner's learned order. Only All can cast.
    pub have: bool,
    /// Unlearned moves are represented only by their affinity icons.
    pub future: Vec<Option<u16>>,
    pub list: Vec<FieldSkill>,
    pub patients: Patients,
    pub row: usize,
    pub start: usize,
    pub count: usize,
    pub sort: Option<usize>,
    pub keys: Vec<Action>,
    pub help: String,
    pub macca: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldSkill {
    pub caster: Hero,
    pub entry: crate::battle::Entry,
    pub cost: u32,
    preview: bool,
    field: Option<(bool, u8)>,
}
#[cfg(test)]
impl FieldSkill {
    pub(crate) fn sample(species: u16, name: &str, icon: u16) -> Self {
        Self {
            caster: Hero {
                species,
                smirk: false,
                ailments: 0,
                unit: 1,
                name: "Test".into(),
                hp: 40,
                max_hp: 100,
                mp: 12,
                max_mp: 24,
                level: 12,
            },
            entry: crate::battle::Entry {
                rank: 0,
                name: name.into(),
                icon: Some(icon),
                detail: "5 MP".into(),
                id: None,
            },
            cost: 5,
            preview: false,
            field: None,
        }
    }
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Patients {
    injured: bool,
    fallen: bool,
    spent: bool,
    conditions: u16,
}
impl Patients {
    pub(crate) fn has_fallen(m: &Memory, s: u32) -> Option<bool> {
        Some(Self::read(m, s)?.fallen)
    }
    fn read(m: &Memory, s: u32) -> Option<Self> {
        let mut v = Self::default();
        for i in 0..=24 {
            let (hp, max, mp, limit, state) = if i == 0 {
                (
                    half(m, s + 0xba)?,
                    half(m, s + 0xac)?,
                    half(m, s + 0xbc)?,
                    half(m, s + 0xae)?,
                    half(m, s + 0x102)?,
                )
            } else {
                let id = byte(m, s + 0x917b + i)?;
                if id >= 24 {
                    continue;
                }
                let d = s + u32::from(id) * 0x604;
                (
                    half(m, d + 0x146)?,
                    half(m, d + 0x12a)?,
                    half(m, d + 0x148)?,
                    half(m, d + 0x12c)?,
                    half(m, d + 0x160)?,
                )
            };
            if max == 0 || hp > max {
                continue;
            }
            if hp == 0 || state & 2 != 0 {
                v.fallen = true;
            } else {
                v.injured |= hp < max;
                v.spent |= mp < limit;
                v.conditions |= state;
            }
        }
        Some(v)
    }

    fn accepts(&self, hp: bool, mp: bool, effect: u8) -> bool {
        if effect == 1 {
            return self.fallen;
        }
        if hp && self.injured || mp && self.spent {
            return true;
        }
        if effect == 0 {
            return !hp && !mp;
        }
        crate::battle::cure_mask(effect).is_none_or(|mask| self.conditions & mask != 0)
    }

    // Styling only. The guest can inspect grey rows and owns confirmation.
    pub fn dim(&self, skill: &FieldSkill) -> bool {
        if skill.preview {
            return false;
        }
        skill.caster.hp == 0
            || u32::from(skill.caster.mp) < skill.cost
            || skill
                .field
                .is_none_or(|(hp, effect)| !self.accepts(hp, false, effect))
    }
}
