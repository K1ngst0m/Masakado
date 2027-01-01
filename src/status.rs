//! IV character sheets. The main grid can stay allocated while another
//! controller owns the right hand pane and its own selection.
use crate::{
    battle::{skill, skill_help, skill_icon, Entry},
    game::{ptr, read_actions, string, Action, View},
    pages::{byte, half, party, unit, Hero},
    shop::Item,
    stock::{Cell, Stock},
};
use zakuro_core::{memory::Memory, services::hid::PadState as Pad};

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub tag: &'static str,
    pub name: String,
    pub keys: Vec<Action>,
    pub help: [String; 2],
    pub row: usize,
    pub content: Content,
    /// While it makes way for another tab.
    pub turn: Option<Turn>,
}
/// L or R was pressed on a tab.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    /// The number of the next one.
    pub tab: u8,
    /// To the one on its left.
    pub back: bool,
    /// The next one, once the game has it ready.
    pub to: Option<Box<View>>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Enemies(crate::targets::Targets),
    /// The stock with the question whether to delete the chosen one.
    Dismiss {
        slots: Vec<Option<Hero>>,
        grid: Stock,
        answers: Vec<String>,
    },
    Roster {
        slots: Vec<Option<Hero>>,
        grid: Stock,
    },
    Skills {
        inherited: u8,
        entries: Vec<Entry>,
        future: Option<Vec<Option<u16>>>,
    },
    Equipment(Vec<Entry>),
    History {
        first: usize,
        entries: Vec<(u16, u16)>,
        selected: usize,
        sort: Option<usize>,
    },
    Profile {
        alignment: &'static str,
        lines: Vec<String>,
        total: usize,
    },
}

fn profile(m: &Memory, id: u16, first: usize) -> Option<(Vec<String>, usize)> {
    let f = ptr(m, 0x493830 + 16 * 64)?;
    let size = m.plain_read32(0x493834 + 16 * 64)?;
    let i = u32::from(id);
    if m.plain_read32(f + 4)? != u32::from_le_bytes(*b"MSG2") || i >= m.plain_read32(f + 16)? {
        return None;
    }
    let at = f + 32 + 16 * i;
    let n = m.plain_read32(at + 4)?;
    let off = m.plain_read32(at + 8)?;
    if m.plain_read32(at)? != i
        || !(2..=8192).contains(&n)
        || off.checked_add(n)? > size
        || f.checked_add(size).is_none()
    {
        return None;
    }
    let mut lines = vec![];
    let mut start = f + off;
    for p in (start..start + n - 1).step_by(2) {
        match half(m, p)?.swap_bytes() {
            0xffff => {
                if start < p {
                    lines.push(string(m, start, (p - start) as usize)?);
                }
                break;
            }
            0xf801 => {
                lines.push(string(m, start, (p - start) as usize)?);
                start = p + 2;
            }
            _ => {}
        }
    }
    let total = lines.len();
    if first >= total {
        return None;
    }
    Some((lines.into_iter().skip(first).take(8).collect(), total))
}

#[derive(Clone, Copy, PartialEq)]
enum Exchange {
    Battle,
    Revive(u32),
    Summon,
    Delete,
}

// The USA message substitutions are 96-byte Shift-JIS strings. Read them
// only on recipe and roster sheets. The skill panel reuses slot 3 for its target.
pub(crate) fn normal_attack_help(m: &Memory) -> [String; 2] {
    let arg = |i: u32| {
        string(m, 0x4dfc08 + 96 * i, 96)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let (affinity, hits, kind, target) = (arg(7), arg(3), arg(4), arg(5));
    let attack = if kind.is_empty() || hits.is_empty() || target.is_empty() {
        String::new()
    } else {
        format!("Normal attack: {kind} x{hits} hits, {target}")
    };
    [affinity, attack]
}

impl Status {
    pub(crate) fn summoning(&self) -> bool {
        self.tag == "status_transition"
            && matches!(
                &self.content,
                Content::Roster { grid, .. } if grid.phase == 14 && grid.materials.count_ones() == 2
            )
    }

    /// Whether it is the plain page, not one for a swap or a summon.
    pub(crate) fn plain(&self) -> bool {
        self.tag == "status"
    }

    // The old Sort and Profile keys can persist until after the question.
    // Keep the selected demon and the prompt together while input ownership
    // moves from Next to the actual guest answers, then back to the roster.
    pub fn dismiss(m: &Memory) -> Option<Self> {
        let c = ptr(m, 0x43da90)?;
        if m.plain_read32(c + 0x18)? != 25 || m.plain_read32(c + 0x24)? != 23 {
            return None;
        }
        let g = ptr(m, 0x43dcf0)?;
        let s = ptr(m, 0x43e2ac)?;
        let grid = Stock::read(g, s, ptr(m, 0x43dd24), 25, |p| m.plain_read32(p))?;
        if grid.phase != 18 {
            return Self::exchange_grid(m, g, s, grid, Exchange::Delete);
        }
        let slots = Self::roster(m, s, &grid)?;
        let name = slots.get(grid.selected?.index())?.as_ref()?.name.clone();
        let (answers, row, keys) = match crate::game::choices(m) {
            Some(View::Choice {
                rows, row, keys, ..
            }) => (rows, row, keys),
            _ => {
                let next = ptr(m, 0x43e190)
                    .and_then(|w| m.plain_read32(w + 8))
                    .is_some_and(|x| x & 0xffff == 0xb02);
                let keys = if next {
                    vec![Action(zakuro_core::services::hid::PadState::A, "Next")]
                } else {
                    Vec::new()
                };
                (Vec::new(), 0, keys)
            }
        };
        Some(Self {
            turn: None,
            tag: if answers.is_empty() {
                "delete_prompt"
            } else {
                "delete_confirm"
            },
            row,
            keys,
            name,
            help: Default::default(),
            content: Content::Dismiss {
                slots,
                grid,
                answers,
            },
        })
    }

    // Recommended recipes publish their detail tab without leaving
    // phase 2. The final confirmation can do the same during phase 19,
    // in mode 32 after those and in mode 29 after a search. In that phase
    // the skill tab is still the editable fusion page.
    pub fn recommended_tab(m: &Memory) -> Option<Self> {
        let f = ptr(m, 0x43dd68)?;
        let c = ptr(m, 0x43da90)?;
        let h = ptr(m, 0x44e190)?;
        if !matches!(
            (
                m.plain_read32(c + 0x18)?,
                m.plain_read32(f + 0x400)?,
                byte(m, h + 0x3fc)?
            ),
            (8, 2, 1 | 4 | 5) | (29 | 32, 19, 4 | 5)
        ) {
            return None;
        }
        let name = crate::mido::Demon::read(m, half(m, h + 0x47e)?)?.name;
        let keys = match read_actions(m, true) {
            Some(View::Actions(keys)) => keys,
            _ => vec![],
        };
        Self::detail(m, ptr(m, 0x43e2ac)?, h, name, keys)
    }

    pub fn read(m: &Memory) -> Option<Self> {
        let mode = if let Some(c) = ptr(m, 0x43da90) {
            m.plain_read32(c + 0x18)?
        } else {
            let q = ptr(m, 0x439ca8)?.checked_add(0x54a0)?;
            if ptr(m, q)? != ptr(m, 0x435d90)? {
                return None;
            }
            match m.plain_read32(q + 8)? {
                6 => return Self::enemies(m, q),
                7 => 20, // Analyze → Demon uses the camp Status grid.
                mode @ (20 | 21 | 26 | 27) => return Self::battle_roster(m, q, mode),
                _ => return None,
            }
        };
        if !matches!(mode, 11 | 15 | 20 | 29 | 33 | 24) {
            return None;
        }
        let s = ptr(m, 0x43e2ac)?;
        let g = ptr(m, 0x43dcf0)?;
        let h = ptr(m, 0x44e190)?;
        let keys = match read_actions(m, true) {
            Some(View::Actions(k)) => k,
            _ => Vec::new(),
        };
        // Fusion owns H independently of the camp roster. During phase 31
        // the parent is sliding out and the incoming tab may still be empty.
        if mode == 29 {
            let fusion = ptr(m, 0x43dd68)?;
            if m.plain_read32(fusion + 0x400)? != 32 {
                return None;
            }
            let species = half(m, h + 0x47e)?;
            let name = if crate::mido::concealed(m, species) {
                "???".into()
            } else {
                crate::mido::Demon::read(m, species)?.name
            };
            return Self::detail(m, s, h, name, keys);
        }
        // Book has its own phase and can retain a different stock selection.
        if mode == 33 {
            let book = ptr(m, ptr(m, 0x43da10)? + 0x18)?;
            if crate::book::phase(m, book)?.0 != 9 {
                return None;
            }
            let name = crate::mido::Demon::read(m, half(m, h + 0x47e)?)?.name;
            return Self::detail(m, s, h, name, keys);
        }
        // L/R opens the same tabs while targeting an item or field skill.
        // Leave the ordinary target grid with Camp, including the healing pulse.
        if matches!(mode, 11 | 15) && (m.plain_read32(g + 0x24)? != 21 || byte(m, h + 0x3fc)? == 0)
        {
            return None;
        }
        let grid = Stock::read(g, s, ptr(m, 0x43dd24), mode, |p| m.plain_read32(p))?;
        if mode == 24 {
            return Self::exchange_grid(m, g, s, grid, Exchange::Summon);
        }
        if matches!(mode, 11 | 15) && grid.phase == 10 {
            // Group casts have no recipient cursor. L/R inspects the caster
            // shown in the upper sheet, which need not be Flynn.
            let species = half(m, h + 0x47e)?;
            let name = if species == 0xffff {
                Hero::read(m)?.name
            } else {
                crate::mido::Demon::read(m, species)?.name
            };
            return Self::detail(m, s, h, name, keys);
        }
        let slots = Self::roster(m, s, &grid)?;
        let row = grid.selected.map_or(0, Cell::index);
        let name = slots
            .get(row)?
            .as_ref()
            .map_or_else(String::new, |h| h.name.clone());
        let mut help = [String::new(), String::new()];
        let tag = "status";
        if let Some(selected) = grid.sort {
            let root = ptr(m, 0x43da2c)?;
            let keys = if byte(m, root + 0x10)? == 2 {
                help = [0x4d0, 0x510].map(|o| string(m, root + o, 64).unwrap_or_default());
                keys
            } else {
                Vec::new()
            };
            return Some(Self {
                turn: None,
                tag: "status_sort",
                name: "Sort".into(),
                help,
                keys,
                row: selected,
                content: Content::Roster { grid, slots },
            });
        }
        if grid.phase == 8 && m.plain_read32(g + 0x24)? == 21 && byte(m, h + 0x3fc)? != 0 {
            return Self::detail(m, s, h, name, keys);
        }
        // Both tab directions pass through G=0/21, and a one-tick
        // cursor reset can also happen while crossing a stock row.
        if matches!(m.plain_read32(h + 0x400)?, 1 | 2)
            || grid.phase != 8
            || grid.selected.is_none()
            || byte(m, h + 0x3fc)? != 0
        {
            return Some(Self {
                turn: None,
                tag: "status_transition",
                row,
                name,
                content: Content::Roster { grid, slots },
                keys: vec![],
                help,
            });
        }
        if slots.get(row)?.is_some() {
            help = normal_attack_help(m);
        } else {
            help[0] = "Select whose status to view.".to_string();
        }
        Some(Self {
            turn: None,
            tag,
            name,
            keys,
            help,
            row,
            content: Content::Roster { grid, slots },
        })
    }

    fn enemies(m: &Memory, q: u32) -> Option<Self> {
        let s = ptr(m, 0x43e2ac)?;
        let h = ptr(m, 0x44e190)?;
        let grid = crate::battle::Battle::enemy_grid(m, q, 6)?;
        let row = grid.single()?;
        let id = *grid.species.get(row)?;
        let known = byte(m, s + 0xc20e + 52 * u32::from(id))? & 1 != 0;
        let name = if known {
            crate::mido::Demon::read(m, id)?.name
        } else {
            "???".into()
        };
        let keys = match read_actions(m, true) {
            Some(View::Actions(keys)) => keys,
            _ => vec![],
        };
        let tab = byte(m, h + 0x3fc)?;
        if tab != 0 && half(m, h + 0x47e)? == id {
            let mut detail = Self::detail_with_cost(m, s, h, name, keys, Default::default())?;
            if let Content::Skills { future, .. } = &mut detail.content {
                *future = None;
                if detail.tag != "status_transition" {
                    detail.tag = "enemy_skills";
                }
            }
            return Some(detail);
        }
        let ready = tab == 0 && !matches!(m.plain_read32(h + 0x400)?, 1 | 2);
        Some(Self {
            turn: None,
            tag: if ready {
                "enemy_status"
            } else {
                "status_transition"
            },
            row,
            name,
            keys: if ready { keys } else { vec![] },
            help: if known {
                normal_attack_help(m)
            } else {
                [
                    "Ailment resistance: ?".into(),
                    "Normal attack: ? element x ? hits, ?".into(),
                ]
            },
            content: Content::Enemies(grid),
        })
    }

    // Battle Swap and revival skills/items use the stock and status controllers without
    // allocating Camp. Its action strip persists after the roster closes.
    fn battle_roster(m: &Memory, q: u32, mode: u32) -> Option<Self> {
        let g = ptr(m, 0x43dcf0)?;
        let s = ptr(m, 0x43e2ac)?;
        // After confirmation G can linger over the battle even after
        // the character sheet has left the top screen.
        if mode == 27
            && match m.plain_read32(g + 0x1c)? {
                14 => m.plain_read32(g + 0x18)? > 6,
                // The exit phase also runs when opening a detail tab. Only
                // release to battle when we came from the summon animation.
                21 => m.plain_read32(g + 0x24)? == 14,
                _ => false,
            }
        {
            return None;
        }
        let grid = Stock::battle(mode, g, s, ptr(m, 0x43dd24), |a| m.plain_read32(a))?;
        if mode == 27 {
            return Self::lite(m, g, s, grid);
        }
        let action = if matches!(mode, 20 | 21) {
            Exchange::Revive(q)
        } else {
            Exchange::Battle
        };
        Self::exchange_grid(m, g, s, grid, action)
    }

    fn lite(m: &Memory, g: u32, s: u32, mut grid: Stock) -> Option<Self> {
        let h = ptr(m, 0x44e190)?;
        let mut keys = match read_actions(m, true) {
            Some(View::Actions(keys)) => keys,
            _ => Vec::new(),
        };
        let placement = m.plain_read32(g + 0x66c)? == 11;
        // The controller retains both IDs after Back. Only the count
        // commits a parent, and the stock permutation can still change.
        let count = m.plain_read32(g + 0xb3c)?;
        if count > 2 {
            return None;
        }
        let tab = byte(m, h + 0x3fc)?;
        if !placement
            && tab != 0
            && !matches!(grid.phase, 0 | 21)
            && m.plain_read32(g + 0x24)? == 21
        {
            let id = half(m, h + 0x47e)?;
            let name = crate::mido::Demon::read(m, id)
                .map(|d| d.name)
                .unwrap_or_default();
            let mut page = Self::detail(m, s, h, name, keys)?;
            if count == 2 && page.tag != "status_transition" {
                if let Content::Skills { inherited, .. } = &mut page.content {
                    page.tag = match byte(m, g + 0xb42)? {
                        0 => "lite_parent_1",
                        1 => "lite_parent_2",
                        2 => "lite_result",
                        _ => return None,
                    };
                    if page.tag == "lite_result" {
                        for i in 0..8 {
                            if byte(m, h + 0x4c2 + i)? == 1 {
                                *inherited |= 1 << i;
                            }
                        }
                    }
                }
            }
            return Some(page);
        }
        let slots = Self::roster(m, s, &grid)?;
        for p in 0..count {
            let species = half(m, g + 0xb34 + p * 4)?;
            if let Some(i) = slots
                .iter()
                .position(|slot| slot.as_ref().is_some_and(|v| v.species == species))
            {
                grid.materials |= 1 << i;
                if count == 1 {
                    grid.source = Some(if i < 4 {
                        Cell::Party(i)
                    } else {
                        Cell::Stock(i - 4)
                    });
                }
            }
        }
        let row = grid
            .sort
            .or_else(|| grid.selected.map(Cell::index))
            .unwrap_or(0);
        let root = ptr(m, 0x43da2c)?;
        let help = [0x4d0, 0x510].map(|o| string(m, root + o, 64).unwrap_or_default());
        let tag = match grid.phase {
            _ if matches!(m.plain_read32(h + 0x400)?, 1 | 2) => {
                keys.clear();
                "status_transition"
            }
            15 => "lite_sort",
            8 if placement => "lite_place",
            8 if count == 0 => "lite_first",
            8 => "lite_second",
            _ => {
                keys.clear();
                "status_transition"
            }
        };
        Some(Self {
            turn: None,
            tag,
            name: String::new(),
            keys,
            help,
            row,
            content: Content::Roster { slots, grid },
        })
    }

    fn roster(m: &Memory, s: u32, grid: &Stock) -> Option<Vec<Option<Hero>>> {
        let mut slots = vec![None; 4];
        for (i, member) in party(m)? {
            slots[i] = Some(member);
        }
        slots.extend(grid.order.iter().map(|id| id.and_then(|i| unit(m, s, i))));
        Some(slots)
    }

    // Summon, Delete and battle Swap share the same roster and tabs.
    // The source and destination cursors are independent during exchanges.
    fn exchange_grid(m: &Memory, g: u32, s: u32, grid: Stock, action: Exchange) -> Option<Self> {
        let h = ptr(m, 0x44e190)?;
        let slots = Self::roster(m, s, &grid)?;
        let row = grid.selected.map_or(0, Cell::index);
        let member = grid.selected.and_then(|_| slots.get(row)?.as_ref());
        let name = member.map(|v| v.name.clone()).unwrap_or_default();
        let keys = match read_actions(m, true) {
            Some(View::Actions(a)) => a,
            _ => Vec::new(),
        };
        // The action strip can still belong to the roster as Sort opens.
        // Do not leave its shortcuts or help active over the modal list.
        let changing_sort = grid.sort.is_some() && keys.iter().any(|a| a.1 == "Sort");
        let keys = if changing_sort { Vec::new() } else { keys };
        let tab = byte(m, h + 0x3fc)?;
        if tab != 0 && m.plain_read32(g + 0x24)? == 21 && !matches!(grid.phase, 0 | 21) {
            if let Some(detail) = Self::detail(m, s, h, name.clone(), keys.clone()) {
                return Some(detail);
            }
        }
        let transition =
            tab != 0 || matches!(grid.phase, 0 | 21) || matches!(m.plain_read32(h + 0x400)?, 1 | 2);
        let help = if transition || changing_sort {
            Default::default()
        } else if let (Exchange::Revive(q), None) = (action, grid.sort) {
            crate::battle::revival_help(m, q).unwrap_or_default()
        } else if grid.sort.is_some() || member.is_none() {
            let r = ptr(m, 0x43da2c)?;
            [0x4d0, 0x510].map(|o| string(m, r + o, 64).unwrap_or_default())
        } else {
            normal_attack_help(m)
        };
        Some(Self {
            turn: None,
            tag: if matches!(action, Exchange::Summon | Exchange::Delete) {
                match (action, transition, grid.sort.is_some()) {
                    (_, true, _) => "status_transition",
                    (Exchange::Delete, _, true) => "delete_sort",
                    (Exchange::Delete, _, false) => "delete_demon",
                    (_, _, true) => "summon_sort",
                    (_, _, false) => "summon",
                }
            } else if grid.phase == 21 && tab == 0 {
                "swap_close"
            } else if grid.phase == 0 {
                "swap_open"
            } else if transition {
                "status_transition"
            } else if matches!(action, Exchange::Revive(_)) {
                if grid.sort.is_some() {
                    "battle_revive_sort"
                } else {
                    "battle_revive"
                }
            } else if grid.sort.is_some() {
                "battle_swap_sort"
            } else {
                "battle_swap"
            },
            row: grid.sort.unwrap_or(row),
            name,
            keys: if transition { Vec::new() } else { keys },
            help,
            content: Content::Roster { grid, slots },
        })
    }

    fn detail(m: &Memory, s: u32, h: u32, name: String, keys: Vec<Action>) -> Option<Self> {
        Self::detail_with_cost(m, s, h, name, keys, crate::battle::DemonCost::read(m, s)?)
    }
    fn detail_with_cost(
        m: &Memory,
        s: u32,
        h: u32,
        name: String,
        keys: Vec<Action>,
        demon: crate::battle::DemonCost,
    ) -> Option<Self> {
        let mut help: [String; 2] = Default::default();
        let species = half(m, h + 0x47e)?;
        // Unknown enemies and locked special fusions show only affinity icons.
        // Do not resolve names, MP, biography or help for the locked entry.
        let hidden = species != 0xffff && name == "???";
        let (tag, row, content) = match byte(m, h + 0x3fc)? {
            1 => {
                let count = m.plain_read32(h + 0x4f0)?;
                let row = m.plain_read32(h + 0x4f4)? as usize;
                if count > 8 || (row != 0 && row >= count as usize) {
                    return None;
                }
                let hero = species == 0xffff;
                let mut entries = vec![];
                for i in 0..count {
                    let id = u32::from(half(m, h + 0x482 + 2 * i)?);
                    if hidden {
                        entries.push(Entry {
                            id: None,
                            rank: 0,
                            name: "???".into(),
                            icon: skill_icon(m, id),
                            detail: String::new(),
                        });
                        help[0] = "???".into();
                        continue;
                    }
                    let (name, base) = skill(m, id)?;
                    let (rank, cost) = demon.rank_and_cost(m, hero.then_some(s), id, base)?;
                    entries.push(Entry {
                        rank,
                        id: Some(id),
                        name,
                        icon: skill_icon(m, id),
                        detail: format!("{cost} MP"),
                    });
                    if i as usize == row {
                        help = split(&skill_help(m, id).unwrap_or_default());
                    }
                }
                let mut future = vec![];
                if !hero {
                    // Only affinity icons are public before the lesson.
                    for i in 0..8 {
                        let id = u32::from(half(m, h + 0x4a2 + 2 * i)?);
                        if !(1..=500).contains(&id) {
                            break;
                        }
                        future.push(skill_icon(m, id));
                    }
                }
                (
                    "status_skills",
                    row,
                    Content::Skills {
                        inherited: 0,
                        entries,
                        future: (!hero).then_some(future),
                    },
                )
            }
            2 if species == 0xffff => {
                let selected = m.plain_read32(h + 0x584)?;
                let mut row = None;
                let mut entries = vec![];
                for k in 0..7 {
                    let Some(item) = Item::equipped(m, s, k) else {
                        continue;
                    };
                    if selected == k as u32 {
                        row = Some(entries.len());
                        help = split(&item.description(m));
                    }
                    entries.push(Entry {
                        rank: 0,
                        name: item.name,
                        detail: crate::shop::GEAR[k].to_string(),
                        id: None,
                        icon: Some(item.icon),
                    });
                }
                ("status_equip", row?, Content::Equipment(entries))
            }
            4 if species != 0xffff => {
                let count = u32::from(half(m, h + 0x2230)?);
                if count > 1280 {
                    return None;
                }
                let scroll = m.plain_read32(h + 0x2260)?;
                let selected = history_cursor(
                    m.plain_read32(h + 0x225c)?,
                    scroll,
                    m.plain_read32(h + 0x2284)?,
                    count,
                )?;
                let mut entries = Vec::with_capacity(count as usize);
                for i in 0..count {
                    let entry = h + 0xe30 + i * 4;
                    let id = half(m, entry)?;
                    let times = half(m, entry + 2)?;
                    if id == 0 || id >= 1280 || times == 0 {
                        return None;
                    }
                    entries.push((id, times));
                }
                let sort = if m.plain_read32(h + 0x400)? == 20 {
                    let z = ptr(m, 0x43dd24)?;
                    let cur = m.plain_read32(z + 0x7a8)?;
                    if m.plain_read32(z + 0x798)? != 4 || cur >= 4 {
                        return None;
                    }
                    let r = ptr(m, 0x43da2c)?;
                    help = [0x4d0, 0x510].map(|o| string(m, r + o, 64).unwrap_or_default());
                    Some(cur as usize)
                } else {
                    if let Some(&(id, _)) = entries.get(selected) {
                        let unit = crate::mido::Demon::read(m, id)?;
                        help[0] = format!("{}    {}", unit.race, unit.name);
                    }
                    None
                };
                let tag = if sort.is_some() {
                    "history_sort"
                } else {
                    "history"
                };
                (
                    tag,
                    sort.unwrap_or(selected),
                    Content::History {
                        first: if count > 0 { scroll as usize * 4 } else { 0 },
                        entries,
                        selected,
                        sort,
                    },
                )
            }
            5 if species != 0xffff => {
                let row = m.plain_read32(h + 0x22cc)? as usize;
                let (lines, total) = if hidden {
                    (vec![], 0)
                } else {
                    profile(m, species, row)?
                };
                let (base, count) = crate::pages::table(m, 0, 0, 148)?;
                if u32::from(species) >= count {
                    return None;
                }
                let alignment = match byte(m, base + 148 * u32::from(species) + 5)? {
                    1 => "NEUTRAL",
                    4 => "LAW",
                    5 => "CHAOS",
                    _ => "",
                };
                (
                    "status_profile",
                    row,
                    Content::Profile {
                        lines,
                        total,
                        alignment,
                    },
                )
            }
            _ => return None,
        };
        let changing = matches!(m.plain_read32(h + 0x400)?, 1 | 2);
        Some(Self {
            turn: None,
            tag: if changing { "status_transition" } else { tag },
            row,
            name,
            keys: if changing { Vec::new() } else { keys },
            help,
            content,
        })
    }
}

impl Content {
    /// The game's number of a tab, and what the keys to it are called.
    pub fn tab(&self) -> Option<(u8, &'static str)> {
        match self {
            Self::Roster { .. } => Some((0, "All")),
            Self::Skills { .. } => Some((1, "Skill")),
            Self::Equipment(_) => Some((2, "Equip")),
            Self::History { .. } => Some((4, "History")),
            Self::Profile { .. } => Some((5, "Profile")),
            _ => None,
        }
    }
}

impl Status {
    /// Whom an item or a skill is used on, as the tab of cards it also is.
    pub fn recipients(c: &crate::camp::Camp) -> Self {
        let party = (0..4).map(|i| c.members.iter().find(|v| v.0 == i).map(|v| v.1.clone()));
        Self {
            tag: "status",
            name: String::new(),
            keys: c.keys.clone(),
            help: split(&c.help),
            row: c.stock.selected.map_or(0, Cell::index),
            content: Content::Roster {
                slots: party.chain(c.reserves.iter().cloned()).collect(),
                grid: c.stock.clone(),
            },
            turn: None,
        }
    }

    /// The number of the tab the game is at, and whether it is on its way there.
    pub fn heading_for(m: &Memory) -> Option<(u8, bool)> {
        let h = ptr(m, 0x44e190)?;
        let changing = matches!(m.plain_read32(h + 0x400)?, 1 | 2);
        Some((byte(m, h + 0x3fc)?, changing))
    }
}

/// The pages L and R go through. The lists at Mido's are among them.
impl View {
    /// The number the game has for this tab.
    pub fn tab(&self) -> Option<u8> {
        match self {
            Self::Status(v) => v.content.tab().map(|t| t.0),
            Self::Mido(v) => match v.tag {
                "fusion_recommended" | "fusion_pairs" | "fusion_special" | "fusion_inherit" => {
                    Some(0)
                }
                "fusion_confirm" => Some(1),
                _ => None,
            },
            Self::Book(v) => {
                let list = matches!(v.tag, "book" | "register" | "registered" | "book_return");
                (list && v.menu.is_empty() && v.away.is_none()).then_some(0)
            }
            _ => None,
        }
    }

    /// Whether it is a list at Mido's, or the skills before a fusion.
    pub fn listed(&self) -> bool {
        !matches!(self, Self::Status(_)) && self.tab().is_some()
    }

    pub fn turn(&self) -> Option<&Turn> {
        match self {
            Self::Status(v) => v.turn.as_ref(),
            Self::Mido(v) => v.turn.as_ref(),
            Self::Book(v) => v.turn.as_ref(),
            _ => None,
        }
    }

    pub(crate) fn set_turn(&mut self, turn: Option<Turn>) {
        match self {
            Self::Status(v) => v.turn = turn,
            Self::Mido(v) => v.turn = turn,
            Self::Book(v) => v.turn = turn,
            _ => (),
        }
    }

    /// The keys of such a page.
    pub fn tab_keys(&self) -> &[Action] {
        match self {
            Self::Status(v) => &v.keys,
            Self::Mido(v) => &v.keys,
            Self::Book(v) => &v.keys,
            _ => &[],
        }
    }

    pub(crate) fn set_tab_keys(&mut self, keys: Vec<Action>) {
        match self {
            Self::Status(v) => v.keys = keys,
            Self::Mido(v) => v.keys = keys,
            Self::Book(v) => v.keys = keys,
            _ => (),
        }
    }

    /// Keep a tab on show, without its keys, while the game already has the
    /// next one. False if this is no such change.
    pub(crate) fn hold_tab(&mut self, next: &Self, heading: Option<(u8, bool)>) -> bool {
        let (Some(from), Some(to), Some((tab, true))) = (self.tab(), next.tab(), heading) else {
            return false;
        };
        if from == to || to != tab || !(self.listed() || next.listed()) {
            return false;
        }
        match self {
            Self::Status(v) => v.tag = "status_transition",
            Self::Mido(v) => v.phase = 31,
            Self::Book(v) => v.tag = "book_return",
            _ => return false,
        }
        self.set_tab_keys(Vec::new());
        true
    }

    /// Note the tab that takes over from `before`, whose picture stays on
    /// this until the game lets go of it.
    pub(crate) fn follow(
        &mut self,
        m: &Memory,
        heading: Option<(u8, bool)>,
        before: &Self,
        next: Option<Box<Self>>,
    ) {
        let Some(heading) = heading else { return };
        self.turn_to(heading, before, next);
        let Some(mut turn) = self.turn().cloned() else {
            return;
        };
        if let Some(to) = turn
            .to
            .as_mut()
            .filter(|to| !matches!(***to, Self::Mido(_)))
        {
            if let Some(Self::Actions(keys)) = read_actions(m, true) {
                to.set_tab_keys(keys);
            }
        }
        self.set_turn(Some(turn));
    }

    fn turn_to(&mut self, (tab, changing): (u8, bool), before: &Self, next: Option<Box<Self>>) {
        self.set_turn(None);
        let leaves = match self {
            Self::Status(v) => v.tag == "status_transition",
            _ => self.listed() && (changing || before.turn().is_some()),
        };
        // Back from the choice of skills to the list, which is the same tab.
        let choice = |v: &Self| matches!(v, Self::Mido(v) if v.tag == "fusion_inherit");
        let closes =
            choice(self) && matches!(self, Self::Mido(v) if v.transitioning() && !v.handing());
        let onward = matches!(self, Self::Mido(v) if v.onward);
        if !closes && !onward && (!leaves || self.tab().is_none_or(|t| t == tab)) {
            return;
        }
        let label = ["All", "Skill", "Equip", "", "History", "Profile"].get(usize::from(tab));
        let key = |pad| {
            let mut keys = before.tab_keys().iter();
            keys.any(|a| a.0 == pad && Some(&a.1) == label)
        };
        let back = match before.turn() {
            Some(turn) => turn.back,
            None => key(Pad::L) && !key(Pad::R),
        };
        self.set_turn(Some(Turn {
            tab,
            back,
            to: next.filter(|v| {
                v.tab() == Some(tab) && !(closes && choice(v)) && !(onward && !choice(v))
            }),
        }));
    }
}

pub(crate) fn split(text: &str) -> [String; 2] {
    let mut parts = text.lines();
    std::array::from_fn(|_| parts.next().unwrap_or_default().to_owned())
}

fn history_cursor(row: u32, scroll: u32, col: u32, count: u32) -> Option<usize> {
    if count == 0 {
        return Some(0);
    }
    if row >= 9 || col >= 4 || scroll > 320 {
        return None;
    }
    let index = (row + scroll) * 4 + col;
    (index < count).then_some(index as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_list_goes_on_to_the_skills_but_closes_otherwise() {
        let page = |tag, phase, onward| {
            Box::new(View::Mido(crate::mido::Page {
                tag,
                phase,
                onward,
                ..Default::default()
            }))
        };
        for tag in ["fusion_pairs", "fusion_special"] {
            let before = page(tag, 13, false);
            let mut view = page(tag, 33, false);
            view.turn_to((0, false), &before, Some(page(tag, 33, false)));
            assert!(view.turn().is_none());
            let mut view = page(tag, 33, true);
            view.turn_to((0, false), &before, Some(page(tag, 33, true)));
            // It is not the page that comes itself.
            assert!(view.turn().is_some_and(|t| t.to.is_none() && !t.back));
            let mut skills = page("fusion_inherit", 15, false);
            skills.turn_to((0, false), &view, None);
            assert!(skills.turn().is_none());
        }
    }

    #[test]
    fn handing_a_skill_down_does_not_leave_the_page() {
        let page = |phase| {
            View::Mido(crate::mido::Page {
                tag: "fusion_inherit",
                phase,
                ..Default::default()
            })
        };
        for (phase, leaves) in [
            (15, false),
            (16, false),
            (17, false),
            (18, false),
            (31, true),
            (33, true),
        ] {
            let mut view = page(phase);
            view.turn_to((0, false), &page(15), None);
            assert_eq!(view.turn().is_some(), leaves, "{phase}");
        }
    }
    #[test]
    fn history_can_be_empty_or_scrolled() {
        assert_eq!(history_cursor(0, 0, 1, 0), Some(0));
        assert_eq!(history_cursor(0, 0, 1, 2), Some(1));
        assert_eq!(history_cursor(0, 0, 2, 2), None);
        assert_eq!(history_cursor(8, 1, 0, 37), Some(36));
        assert_eq!(history_cursor(0, u32::MAX, 0, 1), None);
    }
}
