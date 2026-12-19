//! A demon can propose changing one of its current skills at level up.
//! The cursor can inspect any old skill. It never changes the proposed slot.
use crate::{
    battle::{skill, skill_flags, skill_help, Entry},
    game::{choices, ptr, read_actions, Action, View},
    pages::{byte, half},
};
use zakuro_core::{memory::Memory, services::hid::PadState as Pad};

#[derive(Debug, Clone, PartialEq)]
pub struct SkillChange {
    pub old: Vec<Entry>,
    pub new: Option<Entry>,
    pub source: Option<usize>,
    pub focus: usize,
    pub inspect: bool,
    pub answers: Option<(Vec<String>, usize)>,
    pub help: [String; 2],
    pub keys: Vec<Action>,
}

fn selection(count: u32, slot: u32, row: u32) -> Option<(usize, usize, usize)> {
    // H counts the proposed skill as a final, separately rendered row.
    if !(2..=9).contains(&count) || slot >= count - 1 || row >= count {
        return None;
    }
    Some(((count - 1) as usize, slot as usize, row as usize))
}

impl SkillChange {
    pub fn read(m: &Memory) -> Option<View> {
        let l = ptr(m, 0x44dc20)?;
        if m.plain_read32(l + 0x352c)? != 15 {
            return None;
        }
        let phase = m.plain_read32(l + 0x3534)?;
        let h = ptr(m, 0x44e190)?;
        let state = m.plain_read32(h + 0x400)?;
        if byte(m, h + 0x3fc)? != 1 || !matches!((state, phase), (11, _) | (14, 6 | 12) | (15, 12))
        {
            return None;
        }
        let count = m.plain_read32(h + 0x4f0)?;
        let slot = m.plain_read32(h + 0x544)?;
        let row = m.plain_read32(h + 0x4f4)?;
        // When accepting, H replaces the skill before the save changes.
        // On refusal it keeps the old list and invalidates the proposed slot.
        let proposed = half(m, h + 0x540)?;
        let replaced = phase == 6 && slot < 8 && half(m, h + 0x482 + 2 * slot)? == proposed;
        let (n, source, focus) = if phase == 12 || replaced {
            if !(1..=9).contains(&count) {
                return None;
            }
            let mut n = count.min(8);
            if matches!(half(m, h + 0x482 + 2 * (n - 1))?, 0 | 0xffff) {
                n -= 1;
            }
            if n == 0 {
                return None;
            }
            let selected = if replaced { slot } else { row.min(n - 1) };
            if selected >= n {
                return None;
            }
            (n as usize, None, selected as usize)
        } else {
            let (n, source, focus) = selection(count, slot, row)?;
            (n, Some(source), focus)
        };
        let entry = |addr| -> Option<Entry> {
            let id = u32::from(half(m, addr)?);
            let (name, mp) = skill(m, id)?;
            Some(Entry {
                rank: 0,
                name,
                detail: format!("{mp} MP"),
                id: Some(id),
                icon: if id > 400 {
                    Some(13)
                } else {
                    skill_flags(m, id).map(|x| u16::from(x & 31))
                },
            })
        };
        let old = (0..n)
            .map(|i| entry(h + 0x482 + 2 * i as u32))
            .collect::<Option<Vec<_>>>()?;
        let new = if source.is_some() {
            Some(entry(h + 0x540)?)
        } else {
            None
        };
        let desc = |e: &Entry| {
            e.id.and_then(|i| skill_help(m, i))
                .unwrap_or_default()
                .replace('\n', "  ")
        };
        let help = [
            desc(old.get(focus).or_else(|| old.get(source?))?),
            new.as_ref().map(desc).unwrap_or_default(),
        ];
        let answers = if matches!(phase, 20 | 21) {
            match choices(m) {
                Some(View::Choice { rows, row, .. }) => Some((rows, row)),
                _ => None,
            }
        } else {
            None
        };
        let inspect = phase == 2;
        let keys = match read_actions(m, true) {
            Some(View::Actions(k))
                if inspect || answers.is_some() || k.iter().any(|a| a.1 == "Next") =>
            {
                k
            }
            _ if matches!(phase, 20 | 21)
                && ptr(m, 0x43e190)
                    .and_then(|w| m.plain_read32(w + 8))
                    .is_some_and(|v| v & 0xffff == 0xb02) =>
            {
                vec![Action(Pad::A, "Next")]
            }
            _ => vec![],
        };
        Some(View::SkillChange(Self {
            old,
            new,
            source,
            focus,
            inspect,
            answers,
            help,
            keys,
        }))
    }
    pub fn tag(&self) -> (&'static str, usize) {
        if self.new.is_none() {
            ("change_result", self.focus)
        } else if let Some((_, i)) = &self.answers {
            ("change_choice", *i)
        } else if self.inspect {
            ("change_skill", self.focus)
        } else {
            ("change_message", self.focus)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::selection;
    #[test]
    fn inspect_preserves_source() {
        for i in 0..3 {
            assert_eq!(selection(3, 1, i), Some((2, 1, i as usize)));
        }
        assert_eq!(selection(9, 7, 8), Some((8, 7, 8)));
        assert_eq!(selection(3, 2, 1), None);
        assert_eq!(selection(1, 0, 0), None);
        assert_eq!(selection(3, u32::MAX, 1), None);
    }
}
