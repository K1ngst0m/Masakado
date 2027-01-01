//! The bar of whoever fights along. It is that of the lower screen, in the
//! middle of the cards, with the HP in digits where it has room for them.
use super::*;
use crate::battle::{Battle, Partner};

/// Pixels here to one of the lower screen, and where the bar is there.
const SCALE: f32 = 1.875;
const ORIGIN: [i32; 2] = [54, 172];
/// In the middle of the cards.
pub(super) const LEFT: i32 = 50;
pub(super) const WIDTH: i32 = 398;
pub(super) const HEIGHT: i32 = 30;
/// How far a hit throws it along the diagonal, two ticks at a time.
const JOLTS: [i32; 8] = [-2, 3, -2, 2, -2, 1, -1, 1];
/// The grey over it all as another takes their turn, and how much of it.
const PALE: (u8, u16) = (0x95, 142);

/// Where it is thrown, with so many steps of it left.
pub fn jolt(left: u32) -> i32 {
    let passed = 14u32.checked_sub(left).filter(|_| left > 0);
    passed.map_or(0, |n| JOLTS.get(n as usize).copied().unwrap_or(0))
}

impl Ui {
    pub(super) fn partner_bar(&mut self, p: &Partner, top: i32, pale: bool) {
        let thrown = (self.feedback.visible.partner_jolt as f32 * SCALE).round() as i32;
        let (left, top) = (LEFT + thrown, top + thrown);
        // Edges on the lower screen to a box on this one.
        let at = |[l, t, r, b]: [i32; 4]| {
            let across = |v: i32| left + ((v - ORIGIN[0]) as f32 * SCALE).round() as i32;
            let down = |v: i32| top + ((v - ORIGIN[1]) as f32 * SCALE).round() as i32;
            [across(l), down(t), across(r) - across(l), down(b) - down(t)]
        };
        let bar = [left, top, WIDTH, HEIGHT];
        let (plate, ink) = (0xe9e7e9, 0x101010);
        self.rect(bar, 0x101410, 255);
        let eye = at([57, 173, 87, 187]);
        if p.escort {
            self.art.eye(&mut self.canvas, p.id, eye, 1.);
        } else {
            let key = self.art.guest_key(p.id);
            self.art.eye_key(&mut self.canvas, key, eye, 1.);
        }
        let name = at([90, 173, 194, 187]);
        self.rect(name, plate, 255);
        // It goes on over the gauge, and ends in a slant cut out of it.
        let end = at([193, 173, 266, 186]);
        self.rect(end, plate, 255);
        self.art
            .sprite(&mut self.canvas, "battlelow", 0, 99, end, 0.94);
        let [l, t, r, b] = [193, 186, 266, 187];
        self.rect(at([l, t, r, b]), 0x101410, 255);
        let [x, y, w, h] = name;
        self.iv_name([x + 7, y + 3, w - 24, h - 4], ink, &p.name, 0.);
        let low = crate::pages::low_hp(p.hp, p.max_hp);
        let gauge = at([194, 184, 263, 186]);
        let [x, y, w, h] = gauge;
        self.art
            .sprite(&mut self.canvas, "battlelow", 0, 8, gauge, 1.);
        let filled = |hp: u16| w * i32::from(hp.min(p.max_hp)) / i32::from(p.max_hp.max(1));
        let now = filled(p.hp).max(i32::from(p.hp > 0));
        if now > 0 {
            let full = if low { 11 } else { 10 };
            self.art
                .sprite(&mut self.canvas, "battlelow", 0, full, [x, y, now, h], 1.);
        }
        if let Some(reach) = self.feedback.visible.drains[4].reach(0, p.hp) {
            let lost = filled(reach) - now;
            if lost > 0 {
                self.rect([x + now, y, lost, h / 2], 0xff9a00, 255);
                self.rect([x + now, y + h / 2, lost, h - h / 2], 0xbd7500, 255);
            }
        }
        let label = at([191, 177, 203, 184]);
        self.art
            .sprite(&mut self.canvas, "battlelow", 0, 6, label, 1.);
        let figures = if low { 0xff3931 } else { 0xffffff };
        let digits = [left + WIDTH - 62, top + 3, 57, 18];
        self.iv_number(digits, figures, &p.hp.to_string(), 1.);
        if pale {
            self.veil(bar, PALE.0, PALE.1);
        }
        let glow = self.feedback.visible.partner_flash;
        if glow > 0 {
            let mut light = Paint {
                blend_mode: tiny_skia::BlendMode::Plus,
                ..Paint::default()
            };
            light.set_color_rgba8(255, 188, 20, glow * 17);
            let [x, y, w, h] = self.canvas.place(bar).map(|v| v as f32);
            if let Some(area) = Rect::from_xywh(x, y, w, h) {
                self.canvas
                    .fill_rect(area, &light, Transform::identity(), None);
            }
        }
    }

    /// Its light while it acts, like that of a card.
    pub(super) fn partner_light(&self, b: &Battle, top: Option<i32>) -> Option<halo::Lit> {
        let top = top.filter(|_| b.partner_acting())?;
        Some(halo::Lit {
            card: [LEFT, top, WIDTH, HEIGHT],
            own: true,
            pulses: true,
            picked: false,
            framed: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hit_throws_the_bar_and_lets_it_rest() {
        let way: Vec<_> = (0..=14).rev().map(jolt).collect();
        assert_eq!(way[..8], JOLTS);
        assert!(way[8..].iter().all(|v| *v == 0));
        assert_eq!(jolt(15), 0);
    }

    #[test]
    fn the_bar_is_over_the_middle_of_the_cards_and_clear_of_them() {
        let formation = cards::Formation::new(708, true);
        let [first, last] = [0, 3].map(|slot| formation.bounds(slot, 0));
        let middle = (first[0] + last[0] + last[2]) / 2;
        assert!((LEFT + WIDTH / 2 - middle).abs() <= 1);
        // With the light of both.
        assert!(formation.partner_y.unwrap() + HEIGHT + 9 <= first[1]);
    }

    #[test]
    fn a_loss_is_orange_and_the_turn_of_another_makes_it_pale() {
        let p = Partner {
            id: 5,
            escort: false,
            name: "Isabeau".into(),
            hp: 80,
            max_hp: 160,
        };
        let pixel = |ui: &Ui, x: i32, y: i32| {
            let at = (4 * (1280 * y + x)) as usize;
            <[u8; 4]>::try_from(&ui.canvas.data()[at..at + 4]).unwrap()
        };
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        ui.partner_bar(&p, 477, false);
        let plate = pixel(&ui, LEFT + 180, 485);
        ui.partner_bar(&p, 477, true);
        let pale = pixel(&ui, LEFT + 180, 485);
        // All of it, and nothing beside it.
        assert!(pixel(&ui, LEFT + WIDTH - 1, 485)[0] > 60);
        assert_eq!(pixel(&ui, LEFT + WIDTH, 485)[3], 0);
        assert_eq!((plate[3], pale[3]), (255, 255));
        assert!(plate[0] > pale[0] && pale[0] > 150);
    }
}
