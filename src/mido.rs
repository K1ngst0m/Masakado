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
    pub horizontal: bool,
    pub row: usize,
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
impl Page {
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
        if keys.iter().any(|k| k.1 == "Next") {
            return None;
        }
        let mut v = Self {
            tag: "mido",
            phase,
            horizontal: false,
            row: 0,
            heading: "Cathedral of Shadows".to_owned(),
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
        let parents = |r: &Recipe| Some([demon(r.parents[0], true)?, demon(r.parents[1], true)?]);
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
                if m.plain_read32(c + 0x18)? != 6 {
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
            Fusion::Conditions {
                row,
                child,
                ways: _,
            } => {
                v.tag = "fusion_conditions";
                v.heading = "Fusion Search".into();
                v.row = row;
                let fields = [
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
                let start = w(0x50c)? as usize;
                let total = w(0x504)? as usize;
                let visible = w(0x4f8)? as usize;
                if visible > 8 || total > fields.len() {
                    return None;
                }
                v.rows = fields
                    .get(start..start + visible)?
                    .iter()
                    .map(|x| x.to_string())
                    .collect();
                // The dropdown cursor can move independently of the applied
                // parent. Validate the saved slot against the selected species.
                for (i, label) in v
                    .rows
                    .iter_mut()
                    .enumerate()
                    .take(2usize.saturating_sub(start))
                {
                    let off = 2 * (i + start) as u32;
                    let slot = half(m, s + 0x1ec34 + off)?;
                    let id = half(m, s + 0x1ec38 + off)?;
                    if slot < 24 && id != 0 {
                        if let Some(h) = unit(m, s, slot as u8).filter(|h| h.species == id) {
                            label.push_str("    /    ");
                            label.push_str(&h.name);
                        }
                    }
                }
                if let Some((i, n)) = child {
                    if start + row > 1 || n > 25 {
                        return None;
                    }
                    v.tag = "fusion_filter";
                    v.row = i;
                    v.heading = fields[start + row].into();
                    v.rows = vec!["Don't specify".into()];
                    for slot in 0..24 {
                        if let Some(u) = unit(m, s, slot) {
                            v.rows.push(u.name)
                        }
                    }
                    if n != v.rows.len() {
                        return None;
                    }
                }
            }
            Fusion::Result { species, ways } => {
                v.tag = "fusion_result";
                v.heading = "Search Results".into();
                let d = demon(species, false)?;
                v.rows.push(d.name.clone());
                v.results.push(d);
                v.help[1] = if ways == 1 {
                    "1 available combination".into()
                } else {
                    format!("{} available combinations", ways)
                };
            }
            Fusion::Pairs {
                options,
                row,
                sort: modal,
            } => {
                v.tag = "fusion_pairs";
                v.heading = "Combination".into();
                v.row = row;
                let first = options.first()?;
                v.results.push(demon(first.result, false)?);
                for r in options {
                    v.pairs.push(parents(&r)?);
                    v.rows.push(String::new())
                }
                v.help = [
                    format!("Select two demons to create {}.", v.results[0].name),
                    String::new(),
                ];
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
