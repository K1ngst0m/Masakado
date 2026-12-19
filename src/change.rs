//! With full slots the player chooses which skill to discard, including
//! the new one. A mutation instead has a fixed source independent of focus.
use crate::{
    battle::{skill_help, Entry},
    game::{choices, ptr, read_actions, Action, View},
    pages::{byte, half, moves},
};
use zakuro_core::{memory::Memory, services::hid::PadState as Pad};

#[derive(Debug, Clone, PartialEq)]
pub struct SkillChange {
    pub learning: bool,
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

fn description(m: &Memory, entry: Option<&Entry>) -> String {
    entry
        .and_then(|e| e.id)
        .and_then(|id| skill_help(m, id))
        .unwrap_or_default()
}

// The new move is counted separately only after the reveal. When keeping
// every old skill the cursor can still point one past the end on exit.
fn discard_cursor(
    n: usize,
    count: usize,
    row: usize,
    phase: u32,
    state: u32,
) -> Option<(usize, bool, bool)> {
    if !(1..=8).contains(&n) || row > n {
        return None;
    }
    match (phase, state) {
        (6, 6 | 7) | (7 | 8, 7) | (3, 7 | 9) if count == n + 1 => {
            Some((row, true, phase == 6 && state == 6))
        }
        (3, 9 | 10) | (4, 3) if count == n => Some((row, false, false)),
        _ => None,
    }
}

impl SkillChange {
    pub fn read(m: &Memory) -> Option<View> {
        let l = ptr(m, 0x44dc20)?;
        let stage = m.plain_read32(l + 0x352c)?;
        if !matches!(stage, 14 | 15) {
            return None;
        }
        let phase = m.plain_read32(l + 0x3534)?;
        let h = ptr(m, 0x44e190)?;
        let state = m.plain_read32(h + 0x400)?;
        if byte(m, h + 0x3fc)? != 1 {
            return None;
        }
        if stage == 14 {
            return Self::discard(m, h, state, phase);
        }
        if !matches!((state, phase), (11, _) | (14, 6 | 12) | (15, 12)) {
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
        let old = moves(m, h + 0x482, n as u32)?;
        let new = if source.is_some() {
            Some(moves(m, h + 0x540, 1)?.pop()?)
        } else {
            None
        };
        let help = [
            description(m, old.get(focus).or_else(|| old.get(source?))),
            description(m, new.as_ref()),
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
            learning: false,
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
    fn discard(m: &Memory, h: u32, state: u32, phase: u32) -> Option<View> {
        if !matches!(phase, 3 | 4 | 6..=8) {
            return None;
        }
        let mut n = 0;
        while n < 8 && matches!(half(m, h + 0x482 + 2 * n)?, 1..=500) {
            n += 1;
        }
        let count = m.plain_read32(h + 0x4f0)? as usize;
        // Y ends the lesson without moving the browse cursor. Once the
        // question opens, use the actual discard slot for both columns.
        let selected = if matches!(phase, 7 | 8) || (phase == 3 && count > n as usize) {
            0x53c
        } else {
            0x4f4
        };
        let row = m.plain_read32(h + selected)? as usize;
        let (focus, pending, inspect) = discard_cursor(n as usize, count, row, phase, state)?;
        let old = moves(m, h + 0x482, n)?;
        let new = if pending {
            Some(moves(m, h + 0x4b2, 1)?.pop()?)
        } else {
            None
        };
        let help = [description(m, old.get(focus)), description(m, new.as_ref())];
        let answers = match phase {
            8 => match choices(m) {
                Some(View::Choice { rows, row, .. }) => Some((rows, row)),
                _ => None,
            },
            _ => None,
        };
        // After acceptance the game reinstates the old End strip while
        // animating the replacement. Only the next lesson can use input.
        let keys = match read_actions(m, true) {
            Some(View::Actions(k)) if inspect || answers.is_some() => k,
            Some(View::Actions(k)) if phase == 8 => {
                let mut hints: Vec<_> = k.into_iter().filter(|a| a.0 == Pad::R).collect();
                if ptr(m, 0x43e190)
                    .and_then(|w| m.plain_read32(w + 8))
                    .is_some_and(|v| v & 0xffff == 0xb02)
                {
                    hints.push(Action(Pad::A, "Next"));
                }
                hints
            }
            _ => vec![],
        };
        Some(View::SkillChange(Self {
            learning: true,
            old,
            new,
            source: None,
            focus,
            inspect,
            answers,
            help,
            keys,
        }))
    }

    pub fn tag(&self) -> (&'static str, usize) {
        if self.learning {
            return if self.new.is_none() {
                ("learn_result", self.focus)
            } else if let Some((_, i)) = &self.answers {
                ("discard_choice", *i)
            } else if self.inspect {
                ("discard_skill", self.focus)
            } else {
                ("discard_message", self.focus)
            };
        }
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
    use super::{discard_cursor, selection};
    #[test]
    fn full_slots_wait_for_reveal_and_release_before_whisper() {
        for n in 4..=8 {
            assert_eq!(discard_cursor(n, n, 0, 6, 6), None);
            assert_eq!(discard_cursor(n, n + 1, n, 6, 6), Some((n, true, true)));
            assert_eq!(discard_cursor(n, n + 1, n, 6, 7), Some((n, true, false)));
            assert_eq!(discard_cursor(n, n + 1, 2, 8, 7), Some((2, true, false)));
            assert_eq!(discard_cursor(n, n + 1, 2, 3, 9), Some((2, true, false)));
            assert_eq!(discard_cursor(n, n, 2, 3, 9), Some((2, false, false)));
            assert_eq!(discard_cursor(n, n, n, 3, 10), Some((n, false, false)));
            assert_eq!(discard_cursor(n, n + 1, n + 1, 6, 6), None);
        }
    }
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
