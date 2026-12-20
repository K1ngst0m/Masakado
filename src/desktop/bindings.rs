//! Profile key names match Dagda. SDL names are persisted independently
//! of controller artwork, so reconnecting a different pad updates the labels.
use super::{Button, Key, Legends, Pad};
use toml_edit::{value, DocumentMut, Item, Table};

pub const ACTIONS: [(&str, Pad, Key, Button); 13] = [
    ("Confirm", Pad::A, Key::Return, Button::South),
    ("Back", Pad::B, Key::Escape, Button::East),
    ("Extra", Pad::X, Key::X, Button::North),
    ("Camp", Pad::Y, Key::Y, Button::West),
    ("L", Pad::L, Key::Q, Button::LeftShoulder),
    ("R", Pad::R, Key::E, Button::RightShoulder),
    ("Start", Pad::START, Key::Space, Button::Start),
    ("Select", Pad::SELECT, Key::Backspace, Button::Back),
    ("Up", Pad::UP, Key::Up, Button::DPadUp),
    ("Down", Pad::DOWN, Key::Down, Button::DPadDown),
    ("Left", Pad::LEFT, Key::Left, Button::DPadLeft),
    ("Right", Pad::RIGHT, Key::Right, Button::DPadRight),
    ("Mapper", Pad::ZL, Key::M, Button::RightStick),
];
const MOVE: [(&str, Key); 4] = [
    ("Move forward", Key::W),
    ("Move back", Key::S),
    ("Move left", Key::A),
    ("Move right", Key::D),
];
pub const BUTTONS: usize = ACTIONS.len();
pub const KEYS: usize = BUTTONS + MOVE.len();

pub fn label(i: usize) -> &'static str {
    if i < BUTTONS {
        ACTIONS[i].0
    } else {
        MOVE[i - BUTTONS].0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bindings {
    keys: [Key; KEYS],
    buttons: [Button; BUTTONS],
}
impl Default for Bindings {
    fn default() -> Self {
        Self {
            keys: std::array::from_fn(|i| {
                if i < BUTTONS {
                    ACTIONS[i].2
                } else {
                    MOVE[i - BUTTONS].1
                }
            }),
            buttons: ACTIONS.map(|a| a.3),
        }
    }
}

// If the requested binding is in use, exchange it with the old one.
// A partial hand-edited profile cannot strand an action without a key.
fn assign<T: Eq>(slots: &mut [T], row: usize, to: T) {
    if let Some(other) = slots.iter().position(|v| *v == to) {
        slots.swap(row, other)
    } else {
        slots[row] = to;
    }
}

impl Bindings {
    pub fn bind_key(&mut self, row: usize, key: Key) -> bool {
        if row >= KEYS
            || matches!(key, Key::F1 | Key::F6 | Key::F10 | Key::F11 | Key::Tab)
            || key.name().is_empty()
            || Key::from_name(key.name()) != Some(key)
        {
            return false;
        }
        assign(&mut self.keys, row, key);
        true
    }
    pub fn bind_button(&mut self, row: usize, b: Button) -> bool {
        if row >= BUTTONS || button_name(b, Legends::default()).is_none() {
            return false;
        }
        assign(&mut self.buttons, row, b);
        true
    }
    pub fn load(doc: &DocumentMut) -> Self {
        let mut b = Self::default();
        for i in 0..KEYS {
            let read = |name: &str| doc.get(name)?.get(label(i))?.as_str();
            if let Some(k) = read("keyboard").and_then(Key::from_name) {
                b.bind_key(i, k);
            }
            if i < BUTTONS {
                if let Some(k) = read("gamepad").and_then(Button::from_string) {
                    b.bind_button(i, k);
                }
            }
        }
        b
    }
    pub fn write(&self, old: &Self, doc: &mut DocumentMut) -> crate::Result<()> {
        // Save a complete edited device. Writing only a swapped row could
        // restore an earlier hand-edited duplicate on the next cold start.
        for (group, dirty, count) in [
            ("keyboard", self.keys != old.keys, KEYS),
            ("gamepad", self.buttons != old.buttons, BUTTONS),
        ] {
            if !dirty {
                continue;
            }
            let table = doc
                .entry(group)
                .or_insert(Item::Table(Table::new()))
                .as_table_like_mut()
                .ok_or_else(|| format!("Invalid [{group}] in settings.toml"))?;
            for i in 0..count {
                let v = if group == "keyboard" {
                    self.keys[i].name().to_owned()
                } else {
                    self.buttons[i].string()
                };
                table.insert(label(i), value(v));
            }
        }
        Ok(())
    }
    pub fn poll(
        &self,
        key: impl Fn(Key) -> bool,
        button: impl Fn(Button) -> bool,
    ) -> (Pad, bool, f32, f32) {
        let mut buttons = Pad::empty();
        let mut mapper = false;
        for (i, (_, pad, _, _)) in ACTIONS.iter().enumerate() {
            if key(self.keys[i]) || button(self.buttons[i]) {
                if *pad == Pad::ZL {
                    mapper = true;
                } else {
                    buttons |= *pad;
                }
            }
        }
        let held = |i: usize| key(self.keys[BUTTONS + i]) as i8;
        (
            buttons,
            mapper,
            (held(3) - held(2)) as f32,
            (held(0) - held(1)) as f32,
        )
    }
    pub fn caption(&self, index: usize, device: Option<Legends>) -> &'static str {
        if let Some(face) = device {
            return self
                .buttons
                .get(index)
                .and_then(|b| button_name(*b, face))
                .unwrap_or("");
        }
        match self.keys[index] {
            Key::Return => "Enter",
            Key::Escape => "Esc",
            Key::Backspace => "Bksp",
            Key::LShift => "L Shift",
            Key::RShift => "R Shift",
            Key::LCtrl => "L Ctrl",
            Key::RCtrl => "R Ctrl",
            key => key.name(),
        }
    }
    pub fn legend(&self, pad: Pad, device: Option<Legends>) -> &'static str {
        ACTIONS
            .iter()
            .position(|a| a.1 == pad)
            .map_or("", |i| self.caption(i, device))
    }
    pub fn move_keys(&self) -> [&'static str; 4] {
        [0, 2, 1, 3].map(|n| self.caption(BUTTONS + n, None))
    }
}

fn button_name(b: Button, Legends(face): Legends) -> Option<&'static str> {
    Some(match b {
        Button::South => face[0],
        Button::East => face[1],
        Button::West => face[2],
        Button::North => face[3],
        Button::LeftShoulder => "LB",
        Button::RightShoulder => "RB",
        Button::RightStick => "R3",
        Button::Start => "Start",
        Button::Back => "Back",
        Button::DPadUp => "Up",
        Button::DPadDown => "Down",
        Button::DPadLeft => "Left",
        Button::DPadRight => "Right",
        Button::LeftPaddle1 => "L4",
        Button::LeftPaddle2 => "L5",
        Button::RightPaddle1 => "R4",
        Button::RightPaddle2 => "R5",
        _ => return None,
    })
}

// Navigation in the host menu stays independent of the game bindings.
#[derive(Default)]
pub struct Editor {
    pub row: usize,
    pub pad: bool,
    pub waiting: bool,
    pub reserved: bool,
}

pub const FIRST: i32 = 123;
pub const HEIGHT: i32 = 27;
const FOOT: i32 = FIRST + HEIGHT * KEYS as i32 + 5;
pub const FOOTER: [[i32; 4]; 2] = [[250, FOOT, 382, 30], [648, FOOT, 382, 30]];
impl Editor {
    pub fn click(&self, x: i32, y: i32) -> Option<crate::settings::Command> {
        use crate::settings::Command::*;
        if self.waiting {
            return Some(Back);
        }
        if !(75..1205).contains(&x) || y < FIRST {
            return None;
        }
        let row = ((y - FIRST) / HEIGHT) as usize;
        if row >= KEYS {
            let index = FOOTER
                .iter()
                .position(|&[l, t, w, h]| (l..l + w).contains(&x) && (t..t + h).contains(&y))?;
            return Some(if index == 0 { Click(KEYS, 0) } else { Back });
        }
        if x < 520 {
            return None;
        }
        let pad = x >= 860;
        if pad && row >= BUTTONS {
            return None;
        }
        Some(Click(row, i32::from(pad)))
    }
    pub fn apply(&mut self, cmd: crate::settings::Command, b: &mut Bindings) -> bool {
        use crate::settings::Command::*;
        if self.waiting {
            if cmd == Back {
                self.waiting = false;
                self.reserved = false;
            }
            return false;
        }
        let last = if self.pad { BUTTONS } else { KEYS };
        match cmd {
            Back => return true,
            Previous => {
                self.row = match self.row {
                    0 => KEYS,
                    KEYS => last - 1,
                    i => i - 1,
                }
            }
            Next => {
                self.row = if self.row == KEYS {
                    0
                } else if self.row + 1 == last {
                    KEYS
                } else {
                    self.row + 1
                }
            }
            Left | Right => {
                // The four movement rows have keyboard bindings only.
                // Never turn a horizontal move into a jump up to Mapper.
                if !(BUTTONS..KEYS).contains(&self.row) {
                    self.pad = !self.pad;
                }
            }
            Click(row, dev) => {
                if row > KEYS || (dev != 0 && (BUTTONS..KEYS).contains(&row)) {
                    return false;
                }
                self.row = row;
                self.pad = dev != 0;
                return self.apply(Confirm, b);
            }
            Confirm if self.row == KEYS => {
                if self.pad {
                    return true;
                }
                *b = Bindings::default();
            }
            Confirm => self.waiting = true,
        }
        false
    }

    pub fn capture(&mut self, b: &mut Bindings, key: Option<Key>, button: Option<Button>) {
        if !self.waiting {
            return;
        }
        if matches!(key, Some(Key::Escape | Key::F6)) || button == Some(Button::LeftStick) {
            self.waiting = false;
            self.reserved = false;
            return;
        }
        let ok = if self.pad {
            let Some(button) = button else {
                return;
            };
            b.bind_button(self.row, button)
        } else {
            let Some(key) = key else {
                return;
            };
            b.bind_key(self.row, key)
        };
        self.waiting = !ok;
        self.reserved = !ok;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Command::*, Settings};

    #[test]
    fn face_swap_persists_and_tracks_physical_glyphs() -> crate::Result<()> {
        let d = tempfile::tempdir()?;
        let path = d.path().join("settings.toml");
        std::fs::write(&path, "[gamepad]\nFuture = 'reserved'\n")?;
        let mut prefs = Settings::load(d.path())?;
        let initial = prefs;
        let b = &mut prefs.bindings;
        assert!(b.bind_key(0, Key::X));
        assert!(b.bind_button(0, Button::North));
        assert_eq!(b.legend(Pad::X, None), "Enter");
        assert_eq!(b.legend(Pad::X, Some(Default::default())), "A");
        assert_eq!(b.legend(Pad::A, Some(Default::default())), "Y");
        assert_eq!(b.poll(|k| k == Key::X, |_| false).0, Pad::A);
        assert_eq!(b.poll(|_| false, |v| v == Button::South).0, Pad::X);
        prefs.save_changes(initial, d.path())?;
        assert!(std::fs::read_to_string(&path)?.contains("Future"));
        assert_eq!(Settings::load(d.path())?, prefs);
        Ok(())
    }

    #[test]
    fn movement_and_mapper_follow_swaps_without_guest_shoulder_events() {
        let mut b = Bindings::default();
        assert!(b.bind_key(0, Key::W));
        assert_eq!(
            b.poll(|k| k == Key::Return, |_| false),
            (Pad::empty(), false, 0., 1.)
        );
        assert_eq!(b.poll(|k| k == Key::W, |_| false), (Pad::A, false, 0., 0.));
        assert!(b.bind_button(0, Button::RightStick));
        assert_eq!(
            b.poll(|_| false, |k| k == Button::South),
            (Pad::empty(), true, 0., 0.)
        );
        assert_eq!(b.poll(|_| false, |k| k == Button::RightStick).0, Pad::A);
        assert_eq!(b.legend(Pad::ZL, Some(Default::default())), "A");
    }

    #[test]
    fn fixed_stick_and_footer_gaps_never_start_editing_or_reset() {
        let mut e = Editor {
            row: BUTTONS - 1,
            pad: true,
            ..Default::default()
        };
        let mut b = Bindings::default();
        assert!(b.bind_key(0, Key::X));
        e.apply(Next, &mut b);
        assert_eq!((e.row, e.pad), (KEYS, true));
        e.apply(Previous, &mut b);
        e.apply(Left, &mut b);
        for i in BUTTONS..KEYS {
            e.apply(Next, &mut b);
            e.apply(Right, &mut b);
            assert_eq!((e.row, e.pad), (i, false));
            assert_eq!(e.click(875, FIRST + HEIGHT * i as i32 + 4), None);
        }
        for x in [82, 249, 632, 640, 647, 1030] {
            assert_eq!(e.click(x, FOOT + 10), None);
        }
        assert_eq!(e.click(388, FOOT - 1), None);
        assert_eq!(e.click(388, FOOT + 30), None);
        assert_eq!(e.click(812, FOOT + 12), Some(Back));
        assert_ne!(b, Bindings::default());
        e.apply(e.click(388, FOOT + 12).unwrap(), &mut b);
        assert_eq!(b, Bindings::default());
        assert_eq!((e.row, e.pad, e.waiting), (KEYS, false, false));
    }

    #[test]
    fn capture_cancel_reservations_and_reset_never_leave_the_host_page() {
        let mut e = Editor::default();
        let mut b = Bindings::default();
        e.apply(Confirm, &mut b);
        for key in [Key::F1, Key::F10, Key::F11, Key::Tab] {
            e.capture(&mut b, Some(key), None);
            assert!(e.waiting && e.reserved);
        }
        e.capture(&mut b, Some(Key::Escape), None);
        assert!(!e.waiting && !e.reserved);
        let choose = e.click(950, FIRST + 4).unwrap();
        e.apply(choose, &mut b);
        assert!(e.waiting && e.pad);
        e.capture(&mut b, None, Some(Button::LeftStick));
        assert_eq!(b, Bindings::default());
        e.apply(Confirm, &mut b);
        e.capture(&mut b, None, Some(Button::West));
        assert_ne!(b, Bindings::default());
        e.apply(Previous, &mut b);
        assert_eq!(e.row, KEYS);
        e.apply(Left, &mut b);
        assert!(!e.apply(Confirm, &mut b));
        assert_eq!(b, Bindings::default());
        assert!(e.apply(Back, &mut b));
    }
}
