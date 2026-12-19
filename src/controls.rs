use crate::game::View;
use zakuro_core::services::hid::{InputState, PadState as Pad};

#[derive(Default)]
pub struct Controls {
    down: bool,
    consumed: bool,
    pulse: u8,
    goal: Option<Intent>,
    page: Option<(&'static str, usize)>,
    attempts: u8,
    cooldown: u8,
    key: Pad,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Intent {
    Choice(usize),
    Files(usize),
    Camp(usize),
    Roster(crate::stock::Cell),
    History(usize),
    Battle(usize),
    Ally(usize),
    Enemy(usize),
    Move(usize),
    Stat(usize, Pad),
    Engage,
    Key(Pad),
    Title(usize),
    Name(usize),
}
// A grey cell can still be inspected. Its cursor and its confirm
// permission come from different parts of the guest roster controller.
pub(crate) fn focusable(grid: &crate::stock::Stock, cell: crate::stock::Cell) -> bool {
    use crate::stock::Cell;
    grid.selected.is_some()
        && grid.sort.is_none()
        && match cell {
            Cell::Party(i) => i < 4 && (grid.phase == 8 || grid.phase == 4 && i != 0),
            Cell::Stock(i) => i < grid.capacity && matches!(grid.phase, 8 | 6),
        }
}

impl Controls {
    pub fn apply(&mut self, view: &View, i: &mut InputState, click: Option<Intent>) {
        if matches!(view, View::Title { audio: false, .. } | View::Files { .. }) {
            for (a, b) in [(Pad::LEFT, Pad::UP), (Pad::RIGHT, Pad::DOWN)] {
                if i.buttons.contains(a) {
                    i.buttons.remove(a);
                    i.buttons.insert(b);
                }
            }
        }
        let held = i.buttons.contains(Pad::A);
        if !held {
            self.consumed = false
        }
        let active = matches!(view, View::Engage(1));
        if active && ((held && !self.down) || click == Some(Intent::Engage)) {
            self.pulse = 6;
            self.consumed = held;
        }
        self.down = held;
        if self.consumed {
            i.buttons.remove(Pad::A);
        }
        if !active {
            self.pulse = 0
        }
        if self.pulse > 0 {
            i.touch = Some((160, 120));
            self.pulse -= 1;
        }
        let page = (
            view.tag().0,
            match view {
                View::Battle(b) => b.actor,
                View::Camp(c) => c.stock.phase as usize,
                View::Status(crate::status::Status {
                    content: crate::status::Content::Roster { grid, .. },
                    ..
                }) => grid.phase as usize,
                _ => 0,
            },
        );
        if !i.buttons.is_empty() || i.touch.is_some() || self.page != Some(page) {
            self.goal = None;
            self.cooldown = 0;
            self.page = Some(page);
            if !i.buttons.is_empty() || i.touch.is_some() {
                return;
            }
        }
        if let Some(intent) = click {
            self.cooldown = 0;
            self.goal = Some(intent);
            self.attempts = 0;
        }
        if self.cooldown > 0 {
            self.cooldown -= 1;
            if self.cooldown >= 5 {
                i.buttons = self.key
            }
            return;
        }
        let Some(intent) = self.goal.take() else {
            return;
        };
        if self.attempts >= 24 {
            return;
        }
        self.attempts += 1;
        let (from, to) = match (view, intent) {
            (View::Level(v), Intent::Stat(to, dir)) if to < 5 => {
                if v.row == to
                    && !(dir == Pad::LEFT && v.new[to] > v.old[to]
                        || dir == Pad::RIGHT && v.left > 0)
                {
                    return;
                }
                (v.row, to)
            }
            (View::FilePrompt(v), Intent::Choice(to)) => match &v.answers {
                Some((labels, row)) if to < labels.len() => (*row, to),
                _ => return,
            },
            (View::Files { row, .. }, Intent::Files(to)) => (*row, to),
            (View::Apps(v), Intent::Move(to))
                if v.mode == 3
                    && (v.start as usize..v.start as usize + v.rows.len()).contains(&to) =>
            {
                (v.start as usize + v.row, to)
            }
            (View::Apps(v), Intent::Move(to)) if v.mode == 4 => {
                let Some((rows, row)) = &v.confirm else {
                    return;
                };
                if to >= rows.len() {
                    return;
                }
                (*row, to)
            }
            (View::Apps(v), Intent::Move(to)) if v.sort.is_some() && to < 4 => {
                (v.sort.unwrap(), to)
            }
            (View::Lesson(v), Intent::Move(to)) if v.inspectable() && to < v.offered.len() => {
                if v.source == to {
                    return;
                }
                (v.source, to)
            }
            (View::Lesson(v), Intent::Choice(to)) => {
                let Some((answers, row)) = &v.answers else {
                    return;
                };
                if to >= answers.len() {
                    return;
                }
                (*row, to)
            }
            (View::Lesson(v), Intent::Move(to))
                if v.stage == 17 && v.answers.is_none() && v.phase == 2 && to < v.offered.len() =>
            {
                // Passive and duplicate rows can receive focus for help.
                if v.source == to && v.blocked & (1 << to) != 0 {
                    return;
                }
                (v.source, to)
            }
            (View::Lesson(v), Intent::Move(to))
                if v.stage == 17 && v.answers.is_none() && v.phase == 3 && to < v.staged.len() =>
            {
                (v.dest, to)
            }
            (View::Battle(b), Intent::Enemy(to)) if b.mode == 19 => {
                let Some(enemies) = &b.enemies else { return };
                let Some(from) = enemies.single() else { return };
                if !enemies.selectable(to) {
                    return;
                }
                (from, to)
            }
            (View::Battle(b), Intent::Ally(to))
                if b.mode == 34 && b.members.iter().any(|(i, _)| *i == to) =>
            {
                let Some(crate::battle::AllyTarget::Single(from)) = b.target else {
                    return;
                };
                (from, to)
            }
            (View::Status(v), Intent::History(to)) => {
                let crate::status::Content::History {
                    entries,
                    selected,
                    sort: None,
                    ..
                } = &v.content
                else {
                    return;
                };
                if to >= entries.len() {
                    return;
                }
                (*selected, to)
            }
            (View::Status(v), Intent::Choice(to)) => {
                let crate::status::Content::Dismiss { answers, .. } = &v.content else {
                    return;
                };
                if to >= answers.len() {
                    return;
                }
                (v.row, to)
            }
            (View::Status(v), Intent::Roster(to)) => {
                let crate::status::Content::Roster { grid, slots } = &v.content else {
                    return;
                };
                if !focusable(grid, to) || to.index() >= slots.len() || v.tag == "status_transition"
                {
                    return;
                }
                let Some(from) = grid.selected else { return };
                if from == to
                    && grid
                        .recipients
                        .is_some_and(|mask| mask & (1 << to.index()) == 0)
                {
                    return;
                }
                (from.index(), to.index())
            }
            (View::Status(v), Intent::Move(to)) => {
                let len = match &v.content {
                    crate::status::Content::Roster { grid, .. } if grid.sort.is_some() => 6,
                    crate::status::Content::History { sort: Some(_), .. } => 4,
                    crate::status::Content::Skills { entries, .. }
                    | crate::status::Content::Equipment(entries) => entries.len(),
                    _ => return,
                };
                if to >= len {
                    return;
                }
                (v.row, to)
            }
            (View::Shop(v), Intent::Move(to)) => {
                let Some(pair) = v.movement(to) else { return };
                pair
            }
            (View::Book(v), Intent::Move(to)) => {
                let Some(pair) = v.movement(to) else { return };
                pair
            }
            (View::Mido(v), Intent::Camp(to))
                if v.horizontal && (v.start..v.start + v.rows.len()).contains(&to) =>
            {
                (v.start + v.row, to)
            }
            (View::Mido(v), Intent::Move(to))
                if !v.horizontal && (v.start..v.start + v.rows.len()).contains(&to) =>
            {
                (v.start + v.row, to)
            }
            (View::Terminal(v), Intent::Move(to))
                if (v.first..v.first + v.rows.len()).contains(&to) =>
            {
                (v.first + v.row, to)
            }
            (View::Town(v), Intent::Move(to)) if to < v.rows.len() => (v.row, to),
            (View::Challenges(v), Intent::Move(to)) if !v.switching => match v.sort {
                Some(i) if to < 5 => (i, to),
                None if to < v.rows.len() => (v.row, to),
                _ => return,
            },
            (View::Skills(v), Intent::Move(to)) if !v.keys.is_empty() => match v.sort {
                Some(i) if to < 6 => (i, to),
                None if to < v.count => (v.start + v.row, to),
                _ => return,
            },
            (View::Inventory(v), Intent::Move(to)) if !v.keys.is_empty() => match v.sort {
                Some(i) if to < 3 => (i, to),
                None if (v.start..v.start + v.list.len()).contains(&to) => (v.start + v.row, to),
                _ => return,
            },
            (View::Camp(c), Intent::Move(to)) if to < 6 && c.stock.sort.is_some() => {
                (c.stock.sort.unwrap(), to)
            }
            (View::Camp(c), Intent::Roster(to)) if !c.keys.is_empty() => {
                let Some(from) = c.stock.selected else {
                    return;
                };
                if from == to
                    && c.stock
                        .recipients
                        .is_some_and(|mask| mask & (1 << to.index()) == 0)
                {
                    return;
                }
                (from.index(), to.index())
            }
            (View::Camp(c), Intent::Camp(to))
                if c.stock.phase != 0 && c.stock.sort.is_none() && to < c.labels.len() =>
            {
                (c.row, to)
            }
            (View::Battle(b), Intent::Battle(to)) if b.mode == 1 && to < b.commands.len() => {
                (b.row, to)
            }
            (View::Battle(b), Intent::Move(to))
                if matches!(b.mode, 8 | 10 | 12)
                    && (b.first..b.first + b.list.len()).contains(&to) =>
            {
                let current = b.first + b.selected;
                if current == to && b.dimmed & (1 << b.selected) != 0 {
                    return;
                }
                (current, to)
            }
            (View::SkillChange(v), Intent::Move(to)) if v.inspect && to <= v.old.len() => {
                (v.focus, to)
            }
            (View::SkillChange(v), Intent::Choice(to)) => {
                let Some((rows, row)) = &v.answers else {
                    return;
                };
                if to >= rows.len() {
                    return;
                }
                (*row, to)
            }
            (View::Allot(_, Some((rows, row))), Intent::Choice(to)) if to < rows.len() => {
                (*row, to)
            }
            (View::Choice { row, .. }, Intent::Choice(to)) => (*row, to),
            (
                View::Title {
                    row, audio: false, ..
                },
                Intent::Title(to),
            ) => (*row, to),
            (View::Name { row, phase: 2, .. }, Intent::Name(to)) => (*row, to),
            (_, Intent::Key(_)) => (0, 0),
            _ => return,
        };
        let key = if let Intent::Key(key) = intent {
            key
        } else if from == to {
            if let Intent::Stat(_, dir) = intent {
                dir
            } else {
                Pad::A
            }
        } else {
            self.goal = Some(intent);
            match intent {
                Intent::Title(_) => {
                    if (to + 4 - from) % 4 <= 2 {
                        Pad::DOWN
                    } else {
                        Pad::UP
                    }
                }
                Intent::Name(_) if from / 15 != to / 15 => {
                    if from / 15 < to / 15 {
                        Pad::DOWN
                    } else {
                        Pad::UP
                    }
                }
                Intent::Roster(_) | Intent::History(_) if from / 4 != to / 4 => {
                    if from < to {
                        Pad::DOWN
                    } else {
                        Pad::UP
                    }
                }
                Intent::Roster(_)
                | Intent::History(_)
                | Intent::Camp(_)
                | Intent::Enemy(_)
                | Intent::Ally(_)
                | Intent::Battle(_)
                | Intent::Name(_) => {
                    if from < to {
                        Pad::RIGHT
                    } else {
                        Pad::LEFT
                    }
                }
                _ => {
                    if from < to {
                        Pad::DOWN
                    } else {
                        Pad::UP
                    }
                }
            }
        };
        i.buttons = key;
        self.key = key;
        self.cooldown = 8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pointer_confirm_releases_when_the_choice_opens() {
        let mut c = Controls::default();
        let mut i = InputState::default();
        c.apply(&View::ResultNext, &mut i, Some(Intent::Key(Pad::A)));
        assert_eq!(i.buttons, Pad::A);
        let choice = View::Choice {
            battle: false,
            held: None,
            help: Default::default(),
            keys: Vec::new(),
            rows: vec!["Yes".into(), "No".into()],
            row: 0,
        };
        for _ in 0..12 {
            i = InputState::default();
            c.apply(&choice, &mut i, None);
            assert!(i.buttons.is_empty());
        }
    }
    #[test]
    fn touch_only_on_fresh_confirm_and_release_before_next_page() {
        let mut c = Controls::default();
        for (view, held, touch, confirm) in [
            (View::Hidden, true, false, true),
            (View::Engage(1), true, false, true),
            (View::Engage(1), false, false, false),
            (View::Engage(1), true, true, false),
            (View::Engage(1), true, true, false),
            (View::Engage(2), true, false, false),
            (View::Hidden, true, false, false),
            (View::Hidden, false, false, false),
            (View::Hidden, true, false, true),
        ] {
            let mut i = InputState::default();
            i.buttons.set(Pad::A, held);
            c.apply(&view, &mut i, None);
            assert_eq!(i.touch, touch.then_some((160, 120)));
            assert_eq!(i.buttons.contains(Pad::A), confirm);
        }
    }
}
