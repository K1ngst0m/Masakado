//! Translate desktop map gestures into IV touch samples. The field keeps
//! running and owns the browsed floor, discovery, zoom and camera limits.
use crate::{controls::Intent, game::View};
use zakuro_core::services::hid::{InputState, PadState as Pad};

pub const BUTTONS: [Pad; 4] = [Pad::L, Pad::A, Pad::X, Pad::R];
const CONTACTS: [u16; 4] = [79, 106, 133, 160];
#[derive(Default)]
pub struct Mapper {
    open: bool,
    previous: Pad,
    held: Pad,
    contact: Option<(u16, u8)>,
    origin: Option<[f32; 2]>,
    pause: u8,
    dragging: bool,
    mouse_down: bool,
    pan_held: bool,
}
impl Mapper {
    pub fn sync(&mut self, view: &mut View) {
        match view {
            View::Field(c, _) if !c.failed => c.open = self.open,
            _ => self.close(),
        }
    }
    fn close(&mut self) {
        self.open = false;
        self.contact = None;
        self.origin = None;
        self.pause = 0;
        self.dragging = false;
    }
    pub fn apply(
        &mut self,
        view: &View,
        i: &mut InputState,
        click: Option<Intent>,
        mouse: Option<(f32, f32)>,
    ) -> bool {
        let enabled = match view {
            View::Field(c, _) if !c.failed => Some(c.buttons),
            _ => None,
        };
        self.translate(enabled, i, click, mouse)
    }
    fn translate(
        &mut self,
        enabled: Option<[bool; 4]>,
        i: &mut InputState,
        click: Option<Intent>,
        mouse: Option<(f32, f32)>,
    ) -> bool {
        let pressed_mouse = mouse.is_some() && !self.mouse_down;
        self.mouse_down = mouse.is_some();
        let down = i.buttons;
        let tilted = i.circle_x.abs().max(i.circle_y.abs()) >= 0.28;
        self.pan_held &= tilted;
        if !self.open && self.pan_held {
            i.circle_x = 0.;
            i.circle_y = 0.;
        }
        let mut pressed = down & !self.previous;
        self.previous = down;
        self.held &= down;
        i.buttons.remove(self.held | Pad::ZL);
        let Some(enabled) = enabled else {
            self.close();
            return false;
        };
        if let Some(Intent::Key(k)) = click {
            pressed |= k;
        }
        let toggle = pressed.contains(Pad::ZL);
        if !self.open && !toggle {
            return false;
        }
        self.held |= down;
        self.pan_held = tilted;
        let (stick_x, stick_y) = (i.circle_x, i.circle_y);
        *i = InputState::default();
        if toggle || pressed.contains(Pad::B) {
            if self.open {
                self.close()
            } else {
                self.open = true;
            }
            return true;
        }
        for (n, k) in BUTTONS.iter().enumerate() {
            if enabled[n] && pressed.contains(*k) && self.contact.is_none() {
                self.contact = Some((CONTACTS[n], 8));
                if self.origin.take().is_some() || self.dragging {
                    self.dragging = false;
                    self.pause = 2;
                    return true;
                }
                break;
            }
        }
        // Latch button edges during the touch-up gap between two drags.
        if self.pause > 0 {
            self.pause -= 1;
            return true;
        }
        if let Some((y, left)) = self.contact {
            i.touch = Some((307, y));
            if left == 1 {
                self.contact = None;
                self.pause = 3;
            } else {
                self.contact = Some((y, left - 1));
            }
            return true;
        }
        if let Some((x, y)) = mouse {
            // Keep a grabbed map away from the guest's right-hand buttons.
            let x = (x * 1280. - 48.) / 3.;
            let y = (y * 720. - 54.) / 3. + 18.;
            if self.dragging
                || (pressed_mouse
                    && click.is_none()
                    && (0.0..320.).contains(&x)
                    && (18.0..222.).contains(&y))
            {
                self.dragging = true;
                self.origin = None;
                i.touch = Some((x.clamp(4., 289.) as u16, y.clamp(22., 218.) as u16));
                return true;
            }
        } else if self.dragging {
            self.dragging = false;
            self.pause = 2;
            return true;
        }
        let axis = |p, n, a: f32| {
            if down.contains(p) {
                1.
            } else if down.contains(n) {
                -1.
            } else if a.abs() >= 0.28 {
                a
            } else {
                0.
            }
        };
        let x = axis(Pad::RIGHT, Pad::LEFT, stick_x);
        let y = axis(Pad::UP, Pad::DOWN, stick_y);
        if x != 0. || y != 0. {
            let p = self.origin.get_or_insert([160., 120.]);
            i.touch = Some((p[0].round() as u16, p[1].round() as u16));
            p[0] -= x * 3.;
            p[1] += y * 3.;
            if !(25.0..280.).contains(&p[0]) || !(30.0..210.).contains(&p[1]) {
                self.origin = None;
                self.pause = 4;
            }
        } else if self.origin.take().is_some() {
            self.pause = 2;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn map_buttons_have_distinct_touch_and_release_edges() {
        let mut m = Mapper::default();
        let mut tick = |p: Pad| {
            let mut i = InputState {
                buttons: p,
                ..Default::default()
            };
            m.translate(Some([true, true, true, false]), &mut i, None, None);
            i
        };
        assert!(tick(Pad::ZL).buttons.is_empty());
        tick(Pad::empty());
        for t in 0..20 {
            let i = tick(Pad::A);
            assert_eq!(i.touch, (t < 8).then_some((307, 106)));
            assert!(i.buttons.is_empty());
        }
        assert_eq!(tick(Pad::R).touch, None);
        assert_eq!(tick(Pad::L).touch, Some((307, 79)));
        assert_eq!(tick(Pad::B).touch, None);
        assert!(tick(Pad::B).buttons.is_empty());
        tick(Pad::empty());
        assert!(tick(Pad::B).buttons.contains(Pad::B));
    }

    #[test]
    fn dragging_requires_a_new_press_and_cannot_trigger_map_buttons() {
        let mut m = Mapper::default();
        let mut tick = |key: Option<Pad>, mouse| {
            let mut i = InputState::default();
            m.translate(Some([true; 4]), &mut i, key.map(Intent::Key), mouse);
            i.touch
        };
        let overlap = Some((0.76, 0.2));
        assert_eq!(tick(Some(Pad::ZL), overlap), None);
        assert_eq!(tick(None, overlap), None);
        tick(None, None);
        assert_eq!(tick(None, Some((528. / 1280., 0.5))), Some((160, 120)));
        assert_eq!(tick(None, Some((0.97, 0.5))), Some((289, 120)));
        assert_eq!(tick(None, None), None);
        assert_eq!(tick(Some(Pad::X), None), None);
        assert_eq!(tick(None, None), None);
        assert_eq!(tick(None, None), Some((307, 133)));
    }

    #[test]
    fn leaving_while_panning_waits_for_a_neutral_stick() {
        let mut m = Mapper::default();
        let mut tick = |buttons, circle_x| {
            let mut i = InputState {
                buttons,
                circle_x,
                ..Default::default()
            };
            m.translate(Some([true; 4]), &mut i, None, None);
            i
        };
        tick(Pad::ZL, 0.);
        assert_eq!(tick(Pad::empty(), 1.).touch, Some((160, 120)));
        assert_eq!(tick(Pad::empty(), 1.).touch, Some((157, 120)));
        tick(Pad::B, 1.);
        assert_eq!(tick(Pad::empty(), 1.).circle_x, 0.);
        tick(Pad::empty(), 0.);
        assert_eq!(tick(Pad::empty(), 1.).circle_x, 1.);
    }
}
