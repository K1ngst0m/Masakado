//! IV battle controller. Command columns are per actor. Only the active
//! command owns its child grid, which persists across actions and actors.
use crate::game::{actions, ptr, string, Action, View};
use crate::pages::{byte, half, party, table, Hero};
use zakuro_core::memory::Memory;

#[derive(Debug, Clone, PartialEq)]
pub struct Battle {
    pub members: Vec<(usize, Hero)>,
    pub actor: usize,
    pub mode: u32,
    pub row: usize,
    pub commands: Vec<String>,
    pub list: Vec<String>,
    pub selected: usize,
    pub target: Option<usize>,
    pub hits: [i32; 4],
    pub keys: Vec<Action>,
}
fn commands(actor: u32, count: u32) -> &'static [&'static str] {
    match (actor, count) {
        (0, 4) => &["Skill", "Item", "Flee", "Next"],
        (0, 6) => &["Skill", "Item", "Talk", "Swap", "Flee", "Next"],
        (1..=3, 4) => &["Skill", "Swap", "Flee", "Next"],
        _ => &[],
    }
}
fn impact(old: u16, new: u16, shown: u32) -> i32 {
    if old == u16::MAX || !(1..=99999).contains(&shown) {
        return 0;
    }
    (new as i32 - old as i32).signum() * shown as i32
}
fn hit(m: &Memory, fx: u32, i: u32, h: &Hero) -> Option<i32> {
    if byte(m, fx + i)? == 0 || byte(m, fx + 0x4d + i)? != 0 {
        return None;
    }
    Some(impact(
        half(m, fx + 0x11a + 2 * i)?,
        h.hp,
        m.plain_read32(fx + 12 + 4 * i)?,
    ))
}

fn skills(m: &Memory, q: u32, actor: u32, target: bool) -> Option<(Vec<String>, usize)> {
    let count = m.plain_read32(q + 0x1f4)? as usize;
    let row = m.plain_read32(q + 0x1f8)? as usize;
    if row >= count || count > 10 {
        return None;
    }
    let mut ids = Vec::new();
    for i in 0..8 {
        let id = half(m, q + 0x3dc + 16 * actor + 2 * i)? as u32;
        if id == 0 || id == 65535 {
            break;
        }
        ids.push(id);
    }
    let mut labels = vec!["Attack    0 MP".into()];
    match count.checked_sub(ids.len())? {
        1 => {}
        2 if actor == 0 => labels.push("Shoot    0 MP".into()),
        _ => return None,
    }
    for id in ids {
        let (name, mut cost) = skill(m, id)?;
        // Pending MP can still refer to the previous row during navigation.
        if target && row == labels.len() {
            let delta = m.plain_read32(q + 0x430 + 4 * actor)? as i32;
            if (-9999..0).contains(&delta) {
                cost = delta.unsigned_abs()
            }
        }
        labels.push(format!("{name}    {cost} MP"));
    }
    Some((labels, row))
}
fn items(m: &Memory, q: u32) -> Option<(Vec<String>, usize)> {
    let start = m.plain_read32(q + 0x2c4)?;
    let count = m.plain_read32(q + 0x2bc)?;
    let row = m.plain_read32(q + 0x2c0)?;
    if count > 124 || start >= count {
        return None;
    }
    let visible = m.plain_read32(q + 0x2b8)?.min(count - start).min(10);
    if row >= visible {
        return None;
    }
    let s = ptr(m, 0x43e2ac)?;
    let (base, n) = table(m, 8, 1, 128)?;
    let mut rows = Vec::new();
    for i in start..start + visible {
        let id = half(m, q + 0x440 + 2 * i)? as u32;
        if id == 0 || id > n {
            return None;
        }
        let name = string(m, base + (id - 1) * 128, 32)?;
        let owned = half(m, s + 0x9962 + 2 * id)?;
        rows.push(format!("{name}    ×{owned}"));
    }
    Some((rows, row as usize))
}
impl Battle {
    pub fn tag(&self) -> (&'static str, usize) {
        match self.mode {
            1 => ("battle", self.row),
            8 => ("skills", self.selected),
            10 => ("items", self.selected),
            12 => ("talk", self.selected),
            19 => ("target", self.selected),
            34 => ("ally", self.target.unwrap_or(0)),
            _ => ("combat", 0),
        }
    }
    pub fn read(m: &Memory) -> Option<Self> {
        let q = ptr(m, 0x439ca8)? + 0x54a0;
        if ptr(m, q)? != ptr(m, 0x435d90)? {
            return None;
        }
        let mode = m.plain_read32(q + 8)?;
        let actor = m.plain_read32(q + 0x1c)?;
        let members = party(m)?;
        let mut hits = [0; 4];
        for (i, h) in &members {
            hits[*i] = hit(m, q + 0x77c, *i as u32, h).unwrap_or_default()
        }
        let mut b = Self {
            members,
            hits,
            mode,
            actor: actor as usize,
            row: 0,
            commands: Vec::new(),
            list: Vec::new(),
            selected: 0,
            target: None,
            keys: Vec::new(),
        };
        if actor >= 4 || !matches!(mode, 1 | 8 | 10 | 12 | 19 | 34) {
            return Some(b);
        }
        let rail = q + actor * 0x64;
        let count = m.plain_read32(rail + 0x80)?;
        let row = m.plain_read32(rail + 0x90)? as usize;
        let commands = commands(actor, count);
        let Some(&command) = commands.get(row) else {
            return Some(b);
        };
        b.row = row;
        if let Some(View::Actions(keys)) = actions(m) {
            b.keys = keys
        }
        let target = matches!(mode, 19 | 34);
        if !target {
            b.commands = commands.iter().map(|s| s.to_string()).collect()
        }
        if mode == 34 {
            b.target = m
                .plain_read32(q + 0x3b0)
                .filter(|&x| x < 4)
                .map(|x| x as usize)
        }
        let grid = match (command, mode) {
            ("Skill", 8 | 19 | 34) => skills(m, q, actor, target),
            ("Item", 10 | 19 | 34) => items(m, q),
            ("Talk", 12 | 19)
                if m.plain_read32(q + 0x320) == Some(1) && m.plain_read32(q + 0x324) == Some(0) =>
            {
                Some((vec!["Scout".into()], 0))
            }
            _ => None,
        };
        if let Some((labels, selected)) = grid {
            b.selected = selected;
            b.list = labels;
        }
        Some(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actor_changes_the_four_command_strip() {
        assert_eq!(commands(0, 4)[1], "Item");
        assert_eq!(commands(1, 4)[1], "Swap");
        assert_eq!(commands(0, 6)[2], "Talk");
        assert!(commands(4, 4).is_empty());
    }
    #[test]
    fn hit_uses_effect_value_even_if_recovery_caps() {
        assert_eq!(impact(51, 68, 50), 50);
        assert_eq!(impact(68, 60, 8), -8);
        assert_eq!(impact(68, 68, 8), 0);
        assert_eq!(impact(65535, 68, 8), 0);
    }
}

pub(crate) fn skill(m: &Memory, id: u32) -> Option<(String, u32)> {
    let (base, n) = table(m, 4, 0, 104)?;
    if id == 0 || id > 500 || id > n {
        return None;
    }
    let at = base + (id - 1) * 104;
    if half(m, at + 32)? as u32 != id {
        return None;
    }
    let addr = m.plain_read32(0x446548 + 4 * id)?;
    if !(0x100000..0x430000).contains(&addr) {
        return None;
    }
    Some((string(m, addr, 48)?, byte(m, at + 34)? as u32))
}
