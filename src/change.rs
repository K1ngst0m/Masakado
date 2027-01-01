//! With full slots the player chooses which skill to discard, including
//! the new one. A mutation instead has a fixed source independent of focus.
use crate::{
    battle::{skill_help, Entry},
    game::{ptr, read_actions, sliding_choices, Action, View},
    pages::{byte, half, moves},
};
use zakuro_core::{memory::Memory, services::hid::PadState as Pad};

#[derive(Debug, Clone, PartialEq)]
pub struct SkillChange {
    /// Whose skills they are, and how many there can be.
    pub name: String,
    pub capacity: usize,
    pub learning: bool,
    /// Those to come, by their affinities and never their names. Beside a new
    /// skill only an evolution discloses them.
    pub future: Vec<Option<u16>>,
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

/// The affinities of what it may learn later on.
fn to_come(m: &Memory, h: u32, old: &[Entry], new: Option<&Entry>) -> Option<Vec<Option<u16>>> {
    let mut future = Vec::new();
    for i in 0..8 {
        let id = u32::from(half(m, h + 0x4a2 + 2 * i)?);
        if !(1..=500).contains(&id) {
            break;
        }
        if !old.iter().chain(new).any(|e| e.id == Some(id)) {
            future.push(crate::battle::skill_icon(m, id));
        }
    }
    Some(future)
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
    evolution: bool,
) -> Option<(usize, bool, bool)> {
    if !(1..=8).contains(&n) || row > n {
        return None;
    }
    match (phase, state) {
        (0..=2, 3) if evolution && count == n && row < n => Some((row, false, false)),
        // A new evolution skill is revealed before it becomes selectable.
        (6, 6) if evolution && count == n => Some((row, true, false)),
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
        match (stage, byte(m, h + 0x3fc)?) {
            // An evolved demon presents a queue of skills without opening
            // the ordinary Skills tab. The proposed move is the queue head.
            (14, 0) => return Self::discard(m, [l, h], state, phase, true),
            (14, 1) => return Self::discard(m, [l, h], state, phase, false),
            (15, 1) => {}
            _ => return None,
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
            match sliding_choices(m) {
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
        let future = match &new {
            Some(_) => Vec::new(),
            None => to_come(m, h, &old, None)?,
        };
        let (name, capacity) = crate::pages::learner(m, l)?;
        Some(View::SkillChange(Self {
            name,
            capacity,
            learning: false,
            future,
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
    fn discard(
        m: &Memory,
        [l, h]: [u32; 2],
        state: u32,
        phase: u32,
        evolution: bool,
    ) -> Option<View> {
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
        let (focus, pending, inspect) =
            discard_cursor(n as usize, count, row, phase, state, evolution)?;
        let old = moves(m, h + 0x482, n)?;
        let new = if pending {
            let addr = h + if evolution { 0x4a2 } else { 0x4b2 };
            Some(moves(m, addr, 1)?.pop().filter(|e| e.id.is_some())?)
        } else {
            None
        };
        let future = if evolution || new.is_none() {
            to_come(m, h, &old, new.as_ref())?
        } else {
            Vec::new()
        };
        let (name, capacity) = crate::pages::learner(m, l)?;
        let help = [description(m, old.get(focus)), description(m, new.as_ref())];
        let answers = match phase {
            8 => match sliding_choices(m) {
                Some(View::Choice { rows, row, .. }) => Some((rows, row)),
                _ => None,
            },
            _ => None,
        };
        // After acceptance the game reinstates the old End strip while
        // animating the replacement. Only the next lesson can use input.
        let keys = match read_actions(m, true) {
            Some(View::Actions(k)) if inspect || answers.is_some() || phase <= 2 => k,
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
            name,
            capacity,
            learning: true,
            future,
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
    fn evolution_reveals_each_offer_before_enabling_its_row() {
        assert_eq!(discard_cursor(6, 6, 0, 0, 3, true), Some((0, false, false)));
        assert_eq!(discard_cursor(6, 6, 0, 6, 6, true), Some((0, true, false)));
        assert_eq!(discard_cursor(6, 7, 0, 6, 6, true), Some((0, true, true)));
        // End discards the offer even with the first retained skill highlighted.
        assert_eq!(discard_cursor(6, 7, 6, 8, 7, true), Some((6, true, false)));
        assert_eq!(discard_cursor(6, 6, 6, 6, 6, true), Some((6, true, false)));
        assert_eq!(discard_cursor(6, 7, 5, 6, 6, true), Some((5, true, true)));
        assert_eq!(discard_cursor(6, 6, 5, 3, 9, true), Some((5, false, false)));
    }
    #[test]
    fn full_slots_wait_for_reveal_and_release_before_whisper() {
        for n in 4..=8 {
            assert_eq!(discard_cursor(n, n, 0, 6, 6, false), None);
            assert_eq!(
                discard_cursor(n, n + 1, n, 6, 6, false),
                Some((n, true, true))
            );
            assert_eq!(
                discard_cursor(n, n + 1, n, 6, 7, false),
                Some((n, true, false))
            );
            assert_eq!(
                discard_cursor(n, n + 1, 2, 8, 7, false),
                Some((2, true, false))
            );
            assert_eq!(
                discard_cursor(n, n + 1, 2, 3, 9, false),
                Some((2, true, false))
            );
            assert_eq!(
                discard_cursor(n, n, 2, 3, 9, false),
                Some((2, false, false))
            );
            assert_eq!(
                discard_cursor(n, n, n, 3, 10, false),
                Some((n, false, false))
            );
            assert_eq!(discard_cursor(n, n + 1, n + 1, 6, 6, false), None);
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
