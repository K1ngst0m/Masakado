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
    ("Select", Pad::SELECT, Key::Backspace, Button::RightStick),
    ("Up", Pad::UP, Key::Up, Button::DPadUp),
    ("Down", Pad::DOWN, Key::Down, Button::DPadDown),
    ("Left", Pad::LEFT, Key::Left, Button::DPadLeft),
    ("Right", Pad::RIGHT, Key::Right, Button::DPadRight),
    ("Mapper", Pad::ZL, Key::M, Button::Back),
];
const EXTRA_KEYS: [(&str, Key); 7] = [
    ("Move forward", Key::W),
    ("Move back", Key::S),
    ("Move left", Key::A),
    ("Move right", Key::D),
    ("Fast forward", Key::LShift),
    ("Save field state", Key::F5),
    ("Load field state", Key::F9),
];
pub const BUTTONS: usize = ACTIONS.len();
pub const KEYS: usize = BUTTONS + EXTRA_KEYS.len();

pub fn label(i: usize) -> &'static str {
    if i < BUTTONS {
        ACTIONS[i].0
    } else {
        EXTRA_KEYS[i - BUTTONS].0
    }
}

// The two supplied button sheets assign different shapes to guest A/B/X/Y.
// Keep SDL positions authoritative, including after a user remap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Layout {
    #[default]
    Device,
    Normal,
    Flipped,
}

impl Layout {
    fn faces(self) -> [Button; 4] {
        use Button::*;
        match self {
            Self::Device => [South, East, North, West],
            Self::Normal => [East, South, North, West],
            Self::Flipped => [South, East, West, North],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bindings {
    layout: Layout,
    custom_faces: bool,
    keys: [Key; KEYS],
    buttons: [Button; BUTTONS],
    state_buttons: [Button; 2],
}
impl Default for Bindings {
    fn default() -> Self {
        Self {
            layout: Layout::Device,
            custom_faces: false,
            keys: std::array::from_fn(|i| {
                if i < BUTTONS {
                    ACTIONS[i].2
                } else {
                    EXTRA_KEYS[i - BUTTONS].1
                }
            }),
            buttons: ACTIONS.map(|a| a.3),
            state_buttons: [Button::LeftShoulder, Button::RightShoulder],
        }
    }
}

use mido::assign;
impl Bindings {
    // While editing a name, printable keys belong to SDL text input.
    // Keep the player's gamepad positions and legends.
    pub fn naming(mut self) -> Self {
        self.keys = Self::default().keys;
        for (i, (_, pad, _, _)) in ACTIONS.iter().enumerate() {
            self.keys[i] = match *pad {
                Pad::A => Key::KpEnter,
                Pad::B => Key::Backspace,
                Pad::Y => Key::Return,
                Pad::R => Key::F2,
                _ => self.keys[i],
            };
        }
        self
    }

    pub fn with_buttons(mut self, buttons: &str) -> Self {
        let layout = match buttons {
            "normal" => Layout::Normal,
            "flipped" => Layout::Flipped,
            _ => Layout::Device,
        };
        if !self.custom_faces {
            self.buttons[..4].copy_from_slice(&layout.faces());
        }
        self.layout = layout;
        self
    }

    // buttonhelp/0 stores the four guest legends in A/B/X/Y order.
    pub fn ps_tile(&self, legend: &str) -> Option<u16> {
        if self.layout == Layout::Device {
            return None;
        }
        let pos = self
            .layout
            .faces()
            .iter()
            .position(|&b| ps_name(b) == Some(legend))?;
        Some(11 + pos as u16)
    }

    pub fn is_default(&self) -> bool {
        let mut reset = *self;
        reset.reset();
        *self == reset
    }

    pub fn playstation(&self) -> bool {
        self.layout != Layout::Device
    }

    fn reset(&mut self) {
        self.custom_faces = false;
        self.keys = Self::default().keys;
        self.buttons = Self::default().buttons;
        self.state_buttons = Self::default().state_buttons;
        self.buttons[..4].copy_from_slice(&self.layout.faces());
    }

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
        if (KEYS - 2..KEYS).contains(&row) && button_name(b, Legends::default()).is_some() {
            assign(&mut self.state_buttons, row - (KEYS - 2), b);
            return true;
        }
        if row >= BUTTONS || button_name(b, Legends::default()).is_none() {
            return false;
        }
        let old = self.buttons;
        assign(&mut self.buttons, row, b);
        if old[..4] != self.buttons[..4] {
            self.custom_faces = self.buttons[..4] != self.layout.faces();
        }
        true
    }
    pub fn load(doc: &DocumentMut) -> Self {
        let mut b = Self::default();
        let mut face_override = false;
        for i in 0..KEYS {
            let read = |name: &str| doc.get(name)?.get(label(i))?.as_str();
            if let Some(k) = read("keyboard").and_then(Key::from_name) {
                b.bind_key(i, k);
            }
            if !(BUTTONS..KEYS - 2).contains(&i) {
                if let Some(k) = read("gamepad").and_then(Button::from_string) {
                    if b.bind_button(i, k) && i < 4 {
                        face_override = true;
                    }
                }
            }
        }
        // An explicit South confirm may coincide with the unmodded layout
        // while deliberately overriding the normal PS pack's East confirm.
        b.custom_faces |= face_override;
        b
    }
    pub fn write(&self, old: &Self, doc: &mut DocumentMut) -> crate::Result<()> {
        // Save a complete edited device. Writing only a swapped row could
        // restore an earlier hand-edited duplicate on the next cold start.
        for (group, dirty, count) in [
            ("keyboard", self.keys != old.keys, KEYS),
            (
                "gamepad",
                self.buttons != old.buttons
                    || self.custom_faces != old.custom_faces
                    || self.state_buttons != old.state_buttons,
                KEYS,
            ),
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
                } else if i >= KEYS - 2 {
                    self.state_buttons[i - (KEYS - 2)].string()
                } else if i >= BUTTONS {
                    continue;
                } else if i < 4 && !self.custom_faces {
                    // Keep the preset transient. Reset removes an earlier
                    // override so switching packs picks up its own positions.
                    table.remove(label(i));
                    continue;
                } else {
                    self.buttons[i].string()
                };
                table.insert(label(i), value(v));
            }
        }
        Ok(())
    }
    pub fn boost_key(&self) -> Key {
        self.keys[KEYS - 3]
    }
    pub fn state_button(&self, button: Button) -> Option<bool> {
        self.state_buttons
            .iter()
            .position(|&b| b == button)
            .map(|n| n == 1)
    }
    pub fn state_key(&self, key: Key) -> Option<bool> {
        if key == self.keys[KEYS - 2] {
            Some(false)
        } else if key == self.keys[KEYS - 1] {
            Some(true)
        } else {
            None
        }
    }
    pub fn minimap_key(&self, key: Key) -> bool {
        key == Key::N && !self.keys.contains(&key)
    }
    pub fn field_interact(&self) -> bool {
        mido::camera::Capture::default_interact(self.keys[0], self.keys[5])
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
            if (KEYS - 2..KEYS).contains(&index) {
                return button_name(self.state_buttons[index - (KEYS - 2)], face).unwrap_or("");
            }
            return self
                .buttons
                .get(index)
                .and_then(|&b| {
                    if self.playstation() {
                        ps_name(b).or_else(|| button_name(b, face))
                    } else {
                        button_name(b, face)
                    }
                })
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

fn ps_name(b: Button) -> Option<&'static str> {
    Some(match b {
        Button::South => "×",
        Button::East => "○",
        Button::North => "△",
        Button::West => "□",
        Button::LeftShoulder => "L1",
        Button::RightShoulder => "R1",
        _ => return None,
    })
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
pub const HEIGHT: i32 = 23;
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
        if pad && (BUTTONS..KEYS - 2).contains(&row) {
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
        let last = KEYS;
        match cmd {
            Back => return true,
            Previous => {
                self.row = match self.row {
                    0 => KEYS,
                    KEYS => last - 1,
                    i if self.pad && i == KEYS - 2 => BUTTONS - 1,
                    i => i - 1,
                }
            }
            Next => {
                self.row = if self.row == KEYS {
                    0
                } else if self.pad && self.row + 1 == BUTTONS {
                    KEYS - 2
                } else if self.row + 1 == last {
                    KEYS
                } else {
                    self.row + 1
                }
            }
            Left | Right => {
                // The four movement rows have keyboard bindings only.
                // Never turn a horizontal move into a jump up to Mapper.
                if !(BUTTONS..KEYS - 2).contains(&self.row) {
                    self.pad = !self.pad;
                }
            }
            Click(row, dev) => {
                if row > KEYS || (dev != 0 && (BUTTONS..KEYS - 2).contains(&row)) {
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
                b.reset();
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
    fn ps_modes_track_physical_positions_and_sheet_order() {
        use Button::*;
        for (mode, buttons, labels) in [
            ("normal", [East, South, North, West], ["○", "×", "△", "□"]),
            ("flipped", [South, East, West, North], ["×", "○", "□", "△"]),
        ] {
            let mut b = Bindings::default().with_buttons(mode);
            for (i, button) in buttons.into_iter().enumerate() {
                let pad = ACTIONS[i].1;
                assert_eq!(b.poll(|_| false, |k| k == button).0, pad);
                assert_eq!(b.legend(pad, Some(Default::default())), labels[i]);
                assert_eq!(b.ps_tile(labels[i]), Some(11 + i as u16));
                assert_eq!(b.legend(pad, None), Bindings::default().legend(pad, None));
            }
            b.bind_button(0, buttons[2]);
            assert_eq!(b.caption(0, Some(Default::default())), labels[2]);
            b.reset();
            assert_eq!(b.caption(0, Some(Default::default())), labels[0]);
            assert_eq!(b.with_buttons("default"), Bindings::default());
        }
    }

    #[test]
    fn ps_override_equal_to_device_default_survives_reload_until_reset() -> crate::Result<()> {
        let mut doc = DocumentMut::new();
        let defaults = Bindings::default().with_buttons("normal");
        let mut edited = defaults;
        assert!(edited.bind_button(0, Button::South));
        edited.write(&defaults, &mut doc)?;
        let restored = Bindings::load(&doc).with_buttons("normal");
        assert_eq!(restored, edited);
        assert_eq!(
            restored.ps_tile(restored.caption(0, Some(Default::default()))),
            Some(12)
        );
        edited.reset();
        edited.write(&restored, &mut doc)?;
        assert_eq!(Bindings::load(&doc).with_buttons("normal"), defaults);
        assert_eq!(Bindings::load(&doc), Bindings::default());
        Ok(())
    }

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
    fn legacy_mapper_button_does_not_also_zoom() {
        let mut doc = DocumentMut::new();
        doc["gamepad"]["Mapper"] = value(Button::RightStick.string());
        let b = Bindings::load(&doc);
        assert_eq!(
            b.poll(|_| false, |k| k == Button::RightStick),
            (Pad::empty(), true, 0., 0.)
        );
        assert_eq!(b.poll(|_| false, |k| k == Button::Back).0, Pad::SELECT);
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
        assert_eq!(
            b.poll(|_| false, |k| k == Button::RightStick).0,
            Pad::SELECT
        );
        assert!(b.bind_button(0, Button::Back));
        assert_eq!(
            b.poll(|_| false, |k| k == Button::South),
            (Pad::empty(), true, 0., 0.)
        );
        assert_eq!(b.poll(|_| false, |k| k == Button::Back).0, Pad::A);
        assert_eq!(b.legend(Pad::ZL, Some(Default::default())), "A");
    }

    #[test]
    fn trigger_shortcuts_survive_reload_without_changing_normal_actions() -> crate::Result<()> {
        let mut b = Bindings::default();
        let mut e = Editor::default();
        let cmd = e
            .click(900, FIRST + HEIGHT * (KEYS - 2) as i32 + 3)
            .unwrap();
        e.apply(cmd, &mut b);
        e.capture(&mut b, None, Some(Button::North));
        assert_eq!(b.state_button(Button::North), Some(false));
        assert_eq!(b.poll(|_| false, |k| k == Button::North).0, Pad::X);
        assert!(b.bind_button(KEYS - 1, Button::South));
        let mut doc = DocumentMut::new();
        b.write(&Bindings::default(), &mut doc)?;
        assert_eq!(Bindings::load(&doc), b);
        Ok(())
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
        assert_eq!((e.row, e.pad), (KEYS - 2, true));
        e.apply(Previous, &mut b);
        e.apply(Left, &mut b);
        for i in BUTTONS..KEYS - 2 {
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
