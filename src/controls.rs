use crate::game::View;
use zakuro_core::services::hid::{InputState, PadState as Pad};

#[derive(Default)]
pub struct Controls {
    down: bool,
    consumed: bool,
    pulse: u8,
    goal: Option<(usize, usize)>,
    cooldown: u8,
    key: Pad,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Intent {
    Choice(usize),
    Engage,
    Key(Pad),
    Title(usize),
    Name(usize),
}
impl Controls {
    pub fn apply(&mut self, view: &View, i: &mut InputState, click: Option<Intent>) {
        if matches!(view, View::Title { audio: false, .. }) {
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
        if !i.buttons.is_empty() || i.touch.is_some() {
            self.goal = None;
            return;
        }
        if let Some(intent) = click {
            self.cooldown = 0;
            self.goal = match intent {
                Intent::Choice(to) => Some((0, to)),
                Intent::Title(to) => Some((4, to)),
                Intent::Name(to) => Some((93, to)),
                Intent::Key(key) => {
                    i.buttons = key;
                    self.key = key;
                    self.cooldown = 8;
                    None
                }
                Intent::Engage => None,
            };
        }
        if self.cooldown > 0 {
            self.cooldown -= 1;
            if self.cooldown >= 5 {
                i.buttons = self.key;
            }
            return;
        }
        let Some((count, to)) = self.goal else { return };
        let from = match view {
            View::Choice { row, .. } if count == 0 => *row,
            View::Title {
                row, audio: false, ..
            } if count == 4 => *row,
            View::Name { row, phase: 2, .. } if count == 93 => *row,
            _ => {
                self.goal = None;
                return;
            }
        };
        let key = if from == to || to == 93 {
            self.goal = None;
            if to == 93 {
                Pad::Y
            } else {
                Pad::A
            }
        } else if count == 0 {
            if from < to {
                Pad::DOWN
            } else {
                Pad::UP
            }
        } else if count == 4 {
            if (to + 4 - from) % 4 <= 2 {
                Pad::DOWN
            } else {
                Pad::UP
            }
        } else if from / 15 != to / 15 {
            if from / 15 < to / 15 {
                Pad::DOWN
            } else {
                Pad::UP
            }
        } else if from < to {
            Pad::RIGHT
        } else {
            Pad::LEFT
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
