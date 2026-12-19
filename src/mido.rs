//! Cathedral of Shadows menu, fusion search and inheritance.
use crate::{
    battle::{skill, skill_flags, skill_help, Entry},
    game::{ptr, read_actions, string, Action, View},
    pages::{byte, half, table, unit},
    unite::{Fusion, Recipe},
};
use zakuro_core::memory::Memory;

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub tag: &'static str,
    pub heading: String,
    pub phase: u32,
    pub reveal: u8,
    pub horizontal: bool,
    pub row: usize,
    pub start: usize,
    pub total: usize,
    pub values: Vec<String>,
    pub parent: Option<(Vec<String>, usize)>,
    pub unregistered: Vec<bool>,
    pub limit: u8,
    pub rows: Vec<String>,
    pub species: Vec<u16>,
    pub results: Vec<Demon>,
    pub pairs: Vec<[Demon; 2]>,
    pub candidates: Vec<Entry>,
    pub staged: Vec<Entry>,
    pub help: [String; 2],
    pub keys: Vec<Action>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Demon {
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
            id,
            name: string(m, b + 32 * i, 32)?,
            race: string(m, r + 40 * race, 16)?,
            level,
        })
    }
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

fn keys_for_lobby(keys: &[Action]) -> bool {
    keys.iter().any(|k| k.1 == "Back")
        && !keys
            .iter()
            .any(|k| matches!(k.1, "Zoom in" | "Zoom out" | "Sort"))
}

impl Page {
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
    pub fn read(m: &Memory) -> Option<Self> {
        let f = ptr(m, 0x43dd68)?;
        let c = ptr(m, 0x43da90)?;
        let root = ptr(m, 0x43da2c)?;
        let s = ptr(m, 0x43e2ac)?;
        let w = |off| m.plain_read32(f + off);
        let phase = w(0x400)?;
        let current = Fusion::read(f, |a| m.plain_read32(a))?;
        let Some(View::Actions(keys)) = read_actions(m, true) else {
            return None;
        };
        let notice = keys.iter().any(|k| k.1 == "Next");
        if notice && !matches!(current, Fusion::Pairs { sort: false, .. }) {
            return None;
        }
        let mut v = Self {
            tag: "mido",
            phase,
            reveal: 0,
            horizontal: false,
            row: 0,
            heading: "Cathedral of Shadows".to_owned(),
            start: 0,
            total: 0,
            values: vec![],
            parent: None,
            unregistered: vec![],
            limit: byte(m, s + 0x106)?,
            rows: vec![],
            species: vec![],
            pairs: vec![],
            results: vec![],
            candidates: vec![],
            staged: vec![],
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
        let entry = |id: u16| -> Option<Entry> {
            let id = u32::from(id);
            let (name, cost) = skill(m, id)?;
            Some(Entry {
                name,
                icon: skill_flags(m, id).map(|flags| (flags & 31) as u16),
                detail: format!("{cost} MP"),
                id: Some(id),
            })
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
                if m.plain_read32(c + 0x18)? != 6
                    || byte(m, root + 0x10)? != 2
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
                } else {
                    v.values = (v.start..v.start + visible)
                        .map(|field| applied(m, s, field))
                        .collect::<Option<_>>()?;
                }
            }
            Fusion::Result {
                species,
                row,
                sort: modal,
            } => {
                if modal {
                    v.tag = "fusion_sort";
                    v.heading = "Sort".into();
                    v.row = sort(4)?;
                    v.rows = ["Race", "Level", "Unregistered", "Alphabetic"]
                        .map(String::from)
                        .to_vec();
                } else {
                    v.tag = "fusion_result";
                    v.heading = "Search Results".into();
                    v.horizontal = byte(m, s + 0x1ec4c)? == 0;
                    v.total = species.len();
                    let limit = if v.horizontal { 4 } else { 8 };
                    let scroll = if v.horizontal { w(0x61d4)? } else { w(0x6260)? } as usize;
                    v.start = scroll.min(row).max(row.saturating_sub(limit - 1));
                    v.row = row - v.start;
                    for &id in species.iter().skip(v.start).take(limit) {
                        let d = demon(id, false)?;
                        v.rows.push(d.name.clone());
                        v.unregistered
                            .push(byte(m, s + 0xc20e + 52 * u32::from(id))? & 2 == 0);
                        v.results.push(d);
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
                v.results.push(demon(first.result, false)?);
                let selected = options.get(row)?;
                if selected.from_book.contains(&true) {
                    // 0x183478 publishes the active recipe's quote only.
                    let price = w(0x418)?;
                    let money = m.plain_read32(s + 0x8c)?;
                    v.help = [
                        format!(
                            "Compendium cost   {price} Macca      /      Balance   {money} Macca"
                        ),
                        if price > money {
                            "Not enough Macca.".into()
                        } else {
                            String::new()
                        },
                    ];
                } else {
                    v.help = [
                        format!("Select two demons to create {}.", v.results[0].name),
                        String::new(),
                    ];
                }
                for r in options {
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
                recipe,
                source,
                row,
                staged,
                confirm,
            } => {
                let result = demon(recipe.result, false)?;
                v.tag = if confirm {
                    "fusion_confirm"
                } else {
                    "fusion_inherit"
                };
                v.heading = format!(
                    "{}    /    {}",
                    if confirm { "Confirm" } else { "Select Skills" },
                    result.name
                );
                v.results.push(result);
                v.candidates = source.into_iter().map(entry).collect::<Option<_>>()?;
                v.staged = staged.into_iter().map(entry).collect::<Option<_>>()?;
                v.row = if confirm { w(0x91c0)? as usize } else { row };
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
            .map(|d| d.id)
            .collect();
        Some(v)
    }
}
