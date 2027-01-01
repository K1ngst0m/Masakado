use crate::{
    game::View,
    stock::{Cell, Stock},
};
use zakuro_core::services::hid::{InputState, PadState as Pad};

// Like Dagda, drive the game's own camera in two-tick intervals.
// IV samples the shoulders at 30 Hz. Keep fractional stick travel so
// a shallow tilt turns more slowly without changing the guest clock.
#[derive(Default)]
pub struct Camera {
    travel: f32,
    repeat: Option<Pad>,
    mouse: FieldMouse,
}
#[derive(Default)]
struct FieldMouse {
    travel: f32,
    repeat: Pad,
}
impl FieldMouse {
    // A short click or one motion event can fall between two guest polls.
    // Cover both phases. Never leave a backlog of turns after release.
    fn sample(&mut self, free: bool, dx: f32, attack: bool) -> Pad {
        if !free || !dx.is_finite() {
            *self = Self::default();
            return Pad::empty();
        }
        let mut held = std::mem::take(&mut self.repeat);
        if attack {
            self.repeat |= Pad::X;
        }
        if self.travel * dx < 0. {
            self.travel = 0.;
        }
        self.travel = if dx == 0. {
            0.
        } else {
            (self.travel + dx).clamp(-16., 16.)
        };
        if !held.intersects(Pad::L | Pad::R) && self.travel.abs() >= 4. {
            let turn = if self.travel > 0. { Pad::R } else { Pad::L };
            self.repeat |= turn;
            self.travel -= self.travel.signum() * 4.;
        }
        held |= self.repeat;
        held
    }
}

impl Camera {
    // Before Mapper is installed there is no Chart. The guest still
    // publishes a full 3D field strip on the first visit to Naraku.
    fn field_keys(view: &View) -> Option<&[crate::game::Action]> {
        let keys = match view {
            View::Field(c, keys) if !c.open && !c.city() => keys,
            View::Actions(keys) if keys.iter().any(|k| k.0 == Pad::A && k.1 == "OK") => keys,
            _ => return None,
        };
        keys.iter()
            .any(|k| k.0 == Pad::B && k.1 == "Camera")
            .then_some(keys)
    }
    pub fn field(view: &View) -> bool {
        Self::field_keys(view).is_some()
    }
    pub fn attack(view: &View) -> bool {
        Self::field_keys(view)
            .is_some_and(|keys| keys.iter().any(|k| k.0 == Pad::X && k.1 == "Attack"))
    }
    pub fn apply(&mut self, view: &View, input: &mut InputState, stick: f32, dx: f32, click: bool) {
        let free = Self::field(view)
            && input.touch.is_none()
            && !input
                .buttons
                .intersects(Pad::L | Pad::R | Pad::B | Pad::Y | Pad::ZL);
        let attack = Self::attack(view);
        let mouse = self.mouse.sample(
            free && input.c_stick_x.abs() <= 0.18 && input.buttons.is_empty(),
            dx,
            click && attack,
        );
        input.buttons |= self.sample(free, stick);
        input.buttons |= if attack { mouse } else { mouse & !Pad::X };
    }

    fn sample(&mut self, free: bool, x: f32) -> Pad {
        if !free || !x.is_finite() || x.abs() <= 0.18 {
            self.travel = 0.;
            self.repeat = None;
            return Pad::empty();
        }
        if let Some(key) = self.repeat.take() {
            return key;
        }
        if self.travel * x < 0. {
            self.travel = 0.;
        }
        self.travel += if x.abs() >= 0.95 { x.signum() } else { x };
        let key = if self.travel.abs() >= 1. {
            self.travel -= x.signum();
            if x > 0. {
                Pad::R
            } else {
                Pad::L
            }
        } else {
            Pad::empty()
        };
        self.repeat = Some(key);
        key
    }
}

#[derive(Default)]
pub struct Controls {
    down: bool,
    consumed: bool,
    pulse: u8,
    taps: std::collections::VecDeque<NameKey>,
    tap_tick: u8,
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
    Preview(usize),
    Stat(usize, Pad),
    Engage,
    Key(Pad),
    Title(usize),
    Name(usize),
}
// A grey cell can still be inspected. Its cursor and its confirm
// permission come from different parts of the guest roster controller.
pub(crate) fn focusable(grid: &crate::stock::Stock, cell: crate::stock::Cell) -> bool {
    grid.selected.is_some()
        && grid.sort.is_none()
        && match cell {
            Cell::Party(i) => i < 4 && (grid.phase == 8 || grid.phase == 4 && i != 0),
            Cell::Stock(i) => i < grid.capacity && matches!(grid.phase, 8 | 6),
        }
}

// IV paginates the large stock cards in two banks of twelve. Both
// banks are visible on the host. Move through an edge of the first row
// to reach the other bank, even when its last row is only partly full.
fn roster_direction(g: &Stock, from: Cell, to: Cell) -> Pad {
    if let (Cell::Stock(i), Cell::Stock(j)) = (from, to) {
        if !g.compact && i / 12 != j / 12 {
            if i % 12 >= 4 {
                return Pad::UP;
            }
            return if i % 4 < 2 || g.capacity < 16 {
                Pad::LEFT
            } else {
                Pad::RIGHT
            };
        }
        if i < j && j / 4 * 4 + i % 4 >= g.capacity {
            return Pad::LEFT;
        }
    }
    let (a, b) = (from.index(), to.index());
    if a / 4 != b / 4 {
        if a < b {
            Pad::DOWN
        } else {
            Pad::UP
        }
    } else if a < b {
        Pad::RIGHT
    } else {
        Pad::LEFT
    }
}

// Centres of the IV entry sheet on the 320x240 touch screen. A key may
// be near its neighbours on the host but several D-pad presses away.
fn entry_point(index: usize) -> Option<(u16, u16)> {
    match u16::try_from(index).ok()? {
        i @ 0..=89 => {
            let col = i % 15;
            Some((16 + 20 * col + 4 * (col / 5), 55 + 20 * (i / 15)))
        }
        i @ 90..=92 => Some((100 + 60 * (i - 90), 204)),
        _ => None,
    }
}

enum NameKey {
    Touch((u16, u16)),
    Button(Pad),
}

impl NameKey {
    fn typed(keys: &[String], ch: char) -> Option<Self> {
        let index = match ch {
            '\n' => return Some(Self::Button(Pad::Y)),
            '\u{8}' => return Some(Self::Button(Pad::B)),
            ' ' => 90,
            _ => keys.iter().take(90).position(|s| s.chars().eq([ch]))?,
        };
        entry_point(index).map(Self::Touch)
    }
}

impl Controls {
    #[cfg(test)]
    pub fn apply(&mut self, view: &View, i: &mut InputState, click: Option<Intent>) {
        self.apply_with_text(view, i, click, "");
    }

    pub fn apply_with_text(
        &mut self,
        view: &View,
        i: &mut InputState,
        click: Option<Intent>,
        typed: &str,
    ) {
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
        let roster = match view {
            View::Camp(c) => Some(&c.stock),
            View::Status(crate::status::Status {
                content: crate::status::Content::Roster { grid, .. },
                ..
            }) => Some(grid),
            _ => None,
        };
        // A page turn ignores input for roughly twenty ticks. Resume only
        // the pending destination, and let any live input cancel it.
        if roster.is_some_and(|g| g.phase == 3)
            && matches!(self.goal, Some(Intent::Roster(_)))
            && i.buttons.is_empty()
            && i.touch.is_none()
            && click.is_none()
        {
            self.cooldown = 0;
            return;
        }
        // Menu transitions can still contain the old list. Retire
        // queued pointer presses without swallowing physical input.
        if matches!(view, View::RosterExit { .. })
            || matches!(view, View::Mido(v) if v.transitioning() || v.tag == "fusion_open"
            || (matches!(v.tag,"fusion_special_notice" | "fusion_notice")
                && !matches!(click, Some(Intent::Key(_)))))
        {
            self.goal = None;
            self.cooldown = 0;
            self.page = None;
            return;
        }
        let page = (
            match view {
                View::Mido(v) => v.lobby().unwrap_or(v.tag),
                _ => view.tag().0,
            },
            match view {
                View::Battle(b) => b.actor,
                _ => roster.map_or(0, |grid| grid.phase as usize),
            },
        );
        if !i.buttons.is_empty() || i.touch.is_some() || self.page != Some(page) {
            self.goal = None;
            self.cooldown = 0;
            self.page = Some(page);
            self.taps.clear();
            self.tap_tick = 0;
            if !i.buttons.is_empty() || i.touch.is_some() {
                return;
            }
        }
        // IV edits names on its own touch grid. Keep text, deletion and
        // confirmation in order even if a paste arrives in a single tick.
        if let View::Name { phase: 2, keys, .. } = view {
            self.taps.extend(
                typed
                    .chars()
                    .filter_map(|ch| NameKey::typed(keys, ch))
                    .take(16usize.saturating_sub(self.taps.len())),
            );
            if let Some(Intent::Name(n)) = click {
                if let Some(point) =
                    entry_point(n).filter(|_| keys.get(n).is_some_and(|s| !s.is_empty()))
                {
                    self.taps.push_back(NameKey::Touch(point));
                }
            }
            if matches!(click, None | Some(Intent::Name(_))) && !self.taps.is_empty() {
                // Span the guest's two-tick poll on both press and release.
                self.cooldown = 0;
                if self.tap_tick < 3 {
                    match self.taps.front().unwrap() {
                        NameKey::Touch(point) => i.touch = Some(*point),
                        NameKey::Button(button) => i.buttons = *button,
                    }
                }
                self.tap_tick += 1;
                if self.tap_tick == 6 {
                    self.taps.pop_front();
                    self.tap_tick = 0;
                }
                return;
            }
            self.taps.clear();
            self.tap_tick = 0;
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
            (View::Battle(b), Intent::Choice(to))
                if b.mode == 4 && !b.keys.is_empty() && to < b.commands.len() =>
            {
                (b.row, to)
            }
            (View::Status(v), Intent::Enemy(to)) if v.tag == "enemy_status" => {
                let crate::status::Content::Enemies(grid) = &v.content else {
                    return;
                };
                if v.row == to || !grid.selectable(to) {
                    return;
                }
                (v.row, to)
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
            (View::Status(v), Intent::Move(to)) => {
                let len = match &v.content {
                    crate::status::Content::Roster { grid, .. }
                        if grid.sort.is_some() && !v.keys.is_empty() =>
                    {
                        6
                    }
                    crate::status::Content::History { sort: Some(_), .. } => 4,
                    crate::status::Content::Skills { .. } if v.row == to => return,
                    crate::status::Content::Skills { entries, .. }
                    | crate::status::Content::Equipment(entries) => entries.len(),
                    _ => return,
                };
                if to >= len {
                    return;
                }
                (v.row, to)
            }
            // Relics can be browsed, but only the Settle key may sell them.
            (View::Shop(v), Intent::Move(to)) if v.tag == "shop_appraise" && v.cursor() == to => {
                return
            }
            (View::Shop(v), Intent::Move(to)) => {
                let Some(pair) = v.movement(to) else { return };
                pair
            }
            (View::Book(v), Intent::Move(to)) => {
                let Some(pair) = v.movement(to) else { return };
                pair
            }
            // Open a recommendation from the rail for inspection. Only
            // a subsequent click on the sheet can accept the recipe.
            (View::Mido(v), Intent::Preview(to)) if v.lobby().is_some() && to < v.results.len() => {
                let from = if v.horizontal { v.results.len() } else { v.row };
                if from == to {
                    return;
                }
                (from, to)
            }
            // The menu is below the recommendations. Down to it first.
            (View::Mido(v), Intent::Camp(_)) if v.tag == "fusion_recommended" => {
                (v.row, v.results.len())
            }
            (View::Mido(v), Intent::Camp(to))
                if v.horizontal && (v.start..v.start + v.rows.len()).contains(&to) =>
            {
                (v.start + v.row, to)
            }
            // The final skills can still be browsed, but only the explicit
            // Fusion key may authorize payment. Stop on the requested row.
            (View::Mido(v), Intent::Move(to))
                if v.tag == "fusion_confirm" && v.start + v.row == to =>
            {
                return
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
                None if (v.start..v.start + v.rows.len()).contains(&to) => (v.start + v.row, to),
                _ => return,
            },
            (View::Skills(v), Intent::Move(to)) if !v.keys.is_empty() => match v.sort {
                Some(i) if to < crate::camp::Skills::SORT_LABELS.len() => (i, to),
                None if v.have && v.row == to => return,
                None if to < v.count => (v.start + v.row, to),
                _ => return,
            },
            (View::Inventory(v), Intent::Preview(to))
                if !v.keys.is_empty() && v.sort.is_none() && to < v.total =>
            {
                let current = v.start + v.row;
                if current == to {
                    return;
                }
                (current, to)
            }
            (View::Inventory(v), Intent::Move(to)) if !v.keys.is_empty() => match v.sort {
                Some(i) if to < 3 => (i, to),
                None if (v.start..v.start + v.list.len()).contains(&to) => (v.start + v.row, to),
                _ => return,
            },
            (View::Camp(c), Intent::Move(to))
                if !c.keys.is_empty() && to < 6 && c.stock.sort.is_some() =>
            {
                (c.stock.sort.unwrap(), to)
            }
            (_, Intent::Roster(to)) => {
                let Some(grid) = roster.filter(|grid| focusable(grid, to)) else {
                    return;
                };
                if matches!(view, View::Camp(c) if c.keys.is_empty())
                    || matches!(view, View::Status(s) if s.tag == "status_transition")
                    || matches!(view, View::Status(crate::status::Status {
                        content: crate::status::Content::Roster { slots, .. }, ..
                    }) if to.index() >= slots.len())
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
                if from != to {
                    self.goal = Some(intent);
                    self.key = roster_direction(grid, from, to);
                    self.cooldown = 8;
                    i.buttons = self.key;
                    return;
                }
                (from.index(), to.index())
            }
            (View::Camp(c), Intent::Camp(to))
                if c.stock.phase != 0 && c.stock.sort.is_none() && to < c.labels.len() =>
            {
                (c.row, to)
            }
            (View::Difficulty(v), Intent::Camp(to))
                if !v.keys.is_empty() && to < crate::camp::Difficulty::LABELS.len() =>
            {
                (v.row, to)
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
            (View::SkillChange(v), Intent::Move(to))
                if v.inspect
                    && v.answers.is_none()
                    && to < v.old.len() + usize::from(v.new.is_some()) =>
            {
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
            (View::Choice { opening: true, .. }, Intent::Choice(_)) => return,
            (View::Choice { row, .. }, Intent::Choice(to)) => (*row, to),
            (
                View::Title {
                    row, audio: false, ..
                },
                Intent::Title(to),
            ) => (*row, to),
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
                Intent::Camp(_) if matches!(view, View::Mido(v) if !v.horizontal) => Pad::DOWN,
                Intent::History(_) if from / 4 != to / 4 => {
                    if from < to {
                        Pad::DOWN
                    } else {
                        Pad::UP
                    }
                }
                Intent::History(_)
                | Intent::Camp(_)
                | Intent::Enemy(_)
                | Intent::Ally(_)
                | Intent::Battle(_) => {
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
    #[test]
    fn field_camera_before_mapper_is_not_a_dialogue() {
        use super::*;
        use crate::game::Action;
        let mut keys = vec![
            Action(Pad::Y, "Menu"),
            Action(Pad::X, "Attack"),
            Action(Pad::B, "Camera"),
            Action(Pad::A, "OK"),
        ];
        assert!(Camera::field(&View::Actions(keys.clone())));
        assert!(Camera::attack(&View::Actions(keys.clone())));
        keys.remove(1);
        assert!(!Camera::attack(&View::Actions(keys.clone())));
        keys[1] = Action(Pad::B, "Back");
        assert!(!Camera::field(&View::Actions(keys)));
    }
    use super::*;
    #[test]
    fn field_pointer_covers_both_phases_and_cancels_on_exit() {
        let mut m = FieldMouse::default();
        assert_eq!(m.sample(true, 2., false), Pad::empty());
        assert_eq!(m.sample(true, 2., false), Pad::R);
        assert_eq!(m.sample(true, 0., false), Pad::R);
        assert_eq!(m.sample(true, 0., true), Pad::X);
        assert_eq!(m.sample(true, 0., false), Pad::X);
        assert_eq!(m.sample(true, 0., false), Pad::empty());
        assert_eq!(m.sample(true, -100., false), Pad::L);
        assert_eq!(m.sample(false, 30., true), Pad::empty());
        assert_eq!(m.sample(true, 0., false), Pad::empty());
    }

    #[test]
    fn camera_tilt_covers_both_poll_phases_and_cancels_on_exit() {
        for (x, key, count) in [(0.1, Pad::R, 0), (0.5, Pad::R, 8), (-0.999, Pad::L, 16)] {
            let mut camera = Camera::default();
            let ticks = (0..32).map(|_| camera.sample(true, x)).collect::<Vec<_>>();
            for phase in 0..2 {
                assert_eq!(
                    ticks
                        .iter()
                        .skip(phase)
                        .step_by(2)
                        .filter(|v| **v == key)
                        .count(),
                    count
                );
            }
        }
        let mut camera = Camera::default();
        assert_eq!(camera.sample(true, 1.), Pad::R);
        assert_eq!(camera.sample(false, 1.), Pad::empty());
        assert_eq!(camera.sample(true, -1.), Pad::L);
        assert_eq!(camera.sample(true, 0.), Pad::empty());
    }

    #[test]
    fn analyze_inspects_duplicate_enemy_slots_without_confirming() {
        let mut c = Controls::default();
        let page = |row| {
            View::Status(crate::status::Status {
                turn: None,
                tag: "enemy_status",
                row,
                name: "???".into(),
                keys: vec![],
                help: Default::default(),
                content: crate::status::Content::Enemies(crate::targets::Targets {
                    species: vec![317, 261, 261],
                    marks: 1 << row,
                    horde: None,
                }),
            })
        };
        let mut input = InputState::default();
        c.apply(&page(1), &mut input, Some(Intent::Enemy(2)));
        assert_eq!(input.buttons, Pad::RIGHT);
        for _ in 0..10 {
            input = InputState::default();
            c.apply(&page(2), &mut input, None);
            assert!(!input.buttons.contains(Pad::A));
        }
        assert!(input.buttons.is_empty());
        c.apply(&page(2), &mut input, Some(Intent::Enemy(2)));
        assert!(input.buttons.is_empty());
    }

    #[test]
    fn recommended_shortcut_stops_on_the_requested_preview() {
        let mut c = Controls::default();
        let demon = crate::mido::Demon {
            stock: false,
            fallen: false,
            id: 292,
            name: "Nozuchi".into(),
            race: "Snake".into(),
            level: 18,
        };
        let mut v = crate::mido::Page {
            tag: "mido",
            phase: 2,
            horizontal: true,
            rows: ["Fusion", "Book", "Status", "Talk"]
                .map(String::from)
                .to_vec(),
            pairs: vec![[demon.clone(), demon.clone()]; 3],
            results: vec![demon; 3],
            ..Default::default()
        };
        let mut ui = crate::ui::Ui::new(None, 1.6).unwrap();
        let lobby = View::Mido(v.clone());
        ui.update(&lobby, 1, None);
        let click = ui.hit((1060. / 1280., 155. / 720.), false);
        assert_eq!(click, Some(Intent::Preview(1)));
        let mut input = InputState::default();
        c.apply(&lobby, &mut input, click);
        assert_eq!(input.buttons, Pad::UP);
        v.tag = "fusion_recommended";
        v.horizontal = false;
        v.menu = std::mem::take(&mut v.rows);
        v.rows = vec!["Nozuchi".into(); 3];
        for row in [2, 1] {
            v.row = row;
            for _ in 0..9 {
                input = InputState::default();
                c.apply(&View::Mido(v.clone()), &mut input, None);
                assert!(!input.buttons.contains(Pad::A));
            }
            assert_eq!(input.buttons, if row == 2 { Pad::UP } else { Pad::empty() });
        }
        let sheet = View::Mido(v);
        ui.update(&sheet, 25, None);
        // The menu below it is one more step down, never a confirmation.
        let menu = ui.hit((215. / 1280., 545. / 720.), false);
        assert_eq!(menu, Some(Intent::Camp(1)));
        let mut way = Controls::default();
        let mut down = InputState::default();
        way.apply(&sheet, &mut down, menu);
        assert_eq!(down.buttons, Pad::DOWN);
        // And along it to the one that was clicked.
        let pressed: Vec<_> = (0..16)
            .map(|_| {
                let mut input = InputState::default();
                way.apply(&lobby, &mut input, None);
                input.buttons
            })
            .skip(8)
            .filter(|b| !b.is_empty())
            .collect();
        assert!(!pressed.is_empty() && pressed.iter().all(|&b| b == Pad::RIGHT));
        let click = ui.hit((220. / 1280., 370. / 720.), false);
        assert_eq!(click, Some(Intent::Move(1)));
        c.apply(&sheet, &mut input, click);
        assert_eq!(input.buttons, Pad::A);

        // The same goes for the two menus after it, with two buttons each.
        for (tag, menu) in [
            ("fusion_method", ["Search", "Special"]),
            ("compendium_method", ["View", "Register"]),
        ] {
            let View::Mido(mut v) = lobby.clone() else {
                unreachable!()
            };
            v.tag = tag;
            v.rows = menu.map(String::from).to_vec();
            let small = View::Mido(v.clone());
            ui.update(&small, 26, None);
            let click = ui.hit((1060. / 1280., 155. / 720.), false);
            assert_eq!(click, Some(Intent::Preview(1)));
            let mut way = Controls::default();
            let mut input = InputState::default();
            way.apply(&small, &mut input, click);
            assert_eq!(input.buttons, Pad::UP);
            v.tag = "fusion_recommended";
            v.horizontal = false;
            v.row = 1;
            v.menu = std::mem::replace(&mut v.rows, vec!["Nozuchi".into(); 3]);
            assert_eq!(v.lobby(), Some(tag));
            let sheet = View::Mido(v);
            ui.update(&sheet, 27, None);
            let at = |x: f32| ui.hit((x / 1280., 545. / 720.), false);
            assert_eq!(at(215.), Some(Intent::Camp(0)));
            assert_eq!(at(305.), Some(Intent::Camp(1)));
            // There is nothing where the other menu has more.
            assert_eq!([at(125.), at(395.)], [None; 2]);
        }
    }

    #[test]
    fn inspecting_a_learned_skill_never_sends_a_cast() {
        // Only the guest cursor, count and live strip participate in input.
        let mut page = crate::camp::Skills {
            have: true,
            future: Vec::new(),
            list: Vec::new(),
            patients: Default::default(),
            row: 0,
            start: 0,
            count: 2,
            sort: None,
            keys: vec![crate::game::Action(Pad::B, "Back")],
            help: String::new(),
            macca: 0,
        };
        let mut controls = Controls::default();
        let mut input = InputState::default();
        controls.apply(
            &View::Skills(page.clone()),
            &mut input,
            Some(Intent::Move(1)),
        );
        assert_eq!(input.buttons, Pad::DOWN);
        page.row = 1;
        for _ in 0..12 {
            input = InputState::default();
            controls.apply(&View::Skills(page.clone()), &mut input, None);
            assert!(!input.buttons.contains(Pad::A));
        }
        assert!(input.buttons.is_empty());
        controls.apply(
            &View::Skills(page.clone()),
            &mut input,
            Some(Intent::Move(1)),
        );
        assert!(input.buttons.is_empty());
        page.have = false;
        controls.apply(&View::Skills(page), &mut input, Some(Intent::Move(1)));
        assert_eq!(input.buttons, Pad::A);
    }

    #[test]
    fn browsing_appraised_relics_never_sells_them() {
        let mut page = crate::shop::Shop {
            tag: "shop_appraise",
            count: 3,
            ..Default::default()
        };
        let mut controls = Controls::default();
        for to in [1, 1, 0] {
            let mut input = InputState::default();
            controls.apply(
                &View::Shop(page.clone()),
                &mut input,
                Some(Intent::Move(to)),
            );
            let key = match (page.row, to) {
                (0, 1) => Pad::DOWN,
                (1, 0) => Pad::UP,
                _ => Pad::empty(),
            };
            assert_eq!(input.buttons, key);
            page.row = to;
            for _ in 0..12 {
                input = InputState::default();
                controls.apply(&View::Shop(page.clone()), &mut input, None);
                assert!(!input.buttons.contains(Pad::A));
            }
        }
        let mut input = InputState::default();
        controls.apply(&View::Shop(page), &mut input, Some(Intent::Key(Pad::A)));
        assert_eq!(input.buttons, Pad::A);
    }

    #[test]
    fn pointer_confirm_releases_when_the_choice_opens() {
        let mut c = Controls::default();
        let mut i = InputState::default();
        c.apply(&View::ResultNext, &mut i, Some(Intent::Key(Pad::A)));
        assert_eq!(i.buttons, Pad::A);
        let choice = View::Choice {
            opening: false,
            battle: false,
            elevator: None,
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
    fn an_answer_box_takes_no_click_until_it_is_there() {
        for opening in [true, false] {
            let view = View::Choice {
                opening,
                battle: false,
                elevator: None,
                held: None,
                help: Default::default(),
                keys: Vec::new(),
                rows: vec!["Yes".into(), "No".into()],
                row: 0,
            };
            let mut c = Controls::default();
            let mut i = InputState::default();
            c.apply(&view, &mut i, Some(Intent::Choice(1)));
            assert_eq!(i.buttons.is_empty(), opening);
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
