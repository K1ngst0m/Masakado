//! The light on the cards of whom an item or a skill is used on: the frame of
//! whoever is picked, which comes and goes, the frame of whoever uses the
//! skill, and the flash as it works. It changes every other tick and the rest
//! of the page hardly ever, so it is drawn over again on what was under it.
use super::*;
use crate::stock::{Care, Light};

/// What the frame adds to what is there.
const FRAME: [f32; 3] = [119., 238., 34.];
/// How much of that its glow adds, from the frame outwards by the pixels of a
/// card that is 77 wide.
const GLOW: [f32; 6] = [0.667, 0.533, 0.333, 0.133, 0., 0.];
/// The same light on a small card: there it is weak and everywhere on it, and
/// it hardly shows past the edge.
const SMALL: f32 = 0.29;
const SMALL_GLOW: [f32; 6] = [0.4, 0.27, 0.2, 0.13, 0., 0.];
/// The first color of the flash, and the one it comes to in nine steps.
const FLASH: [[f32; 3]; 2] = [[0.49, 0.855, 0.69], [0., 0.92, 1.]];
/// What is left of a card's own colors while it is picked: more green and
/// less blue. The other is for a card that nothing can be done for.
const PICKED: [[u32; 3]; 2] = [[302, 350, 195], [282, 366, 220]];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Shine {
    /// Around whoever is picked, or all over them on the small cards.
    Picked { small: bool },
    /// Around whoever uses the skill.
    Caster { small: bool },
    /// All over a card as it works, or half of that where the card is faded.
    Flash { faded: bool, small: bool },
}

pub(super) struct Shines {
    cards: Vec<(Box2, Shine)>,
    drawn: Light,
    area: Box2,
    under: Vec<u8>,
}

/// How wide the dark line is that goes around the light panel of a card.
pub(super) fn card_edge([_, _, w, h]: Box2) -> i32 {
    let k = (w as f32 / 77.).min(h as f32 / 39.);
    (k.round() as i32).max(1)
}

/// The page is not solid between its cards, and the light comes on top of what
/// shows through as well. No color can be stronger than the opacity, so that
/// grows where it has to, and brings along the grey that it hides.
fn add(pixel: &mut [u8], light: [u16; 3]) {
    let alpha = u16::from(pixel[3]);
    let lit: [u16; 3] = std::array::from_fn(|i| u16::from(pixel[i]) + light[i]);
    let most = lit.into_iter().max().unwrap_or(0);
    let solid = (2 * most).saturating_sub(alpha).clamp(alpha, 255);
    let hidden = (solid - alpha) / 2;
    for (c, lit) in pixel.iter_mut().zip(lit) {
        *c = (lit + hidden).min(solid) as u8;
    }
    pixel[3] = solid as u8;
}

/// The flash at a step of the game's: green-white, then cyan, then gone.
fn flash(step: u32) -> [f32; 3] {
    let step = step.saturating_sub(1);
    if step >= 14 {
        return [0.; 3];
    }
    let part = step.min(9) as f32 / 9.;
    let left = 1. - 0.112 * step.saturating_sub(9) as f32;
    std::array::from_fn(|i| (FLASH[0][i] + (FLASH[1][i] - FLASH[0][i]) * part) * left)
}

/// How bright the frame is so far out of the card's edge, across and down.
fn frame(across: f32, down: f32, glows: bool) -> f32 {
    let out = across.max(down);
    if out <= -1. {
        0.
    } else if out <= 1. {
        1.
    } else if !glows {
        0.
    } else {
        glow(&GLOW, across - 1., down - 1.)
    }
}

/// The same for the light on a small card.
fn small_light(across: f32, down: f32) -> f32 {
    if across.max(down) <= 0. {
        SMALL
    } else {
        SMALL * glow(&SMALL_GLOW, across, down)
    }
}

fn glow(steps: &[f32; 6], across: f32, down: f32) -> f32 {
    let far = across.max(0.).hypot(down.max(0.));
    let far = (far - 0.5).clamp(0., 4.);
    let near = far as usize;
    steps[near] + (steps[near + 1] - steps[near]) * (far - near as f32)
}

impl Ui {
    /// Turns a card green that has its background only, or all of one that
    /// nothing can be done for.
    pub(super) fn green_card(&mut self, area: Box2, faded: bool) {
        let tone = PICKED[usize::from(faded)];
        self.each_pixel(area, |_, _, pixel| {
            // The same goes for the grey that shows through.
            let grey = u32::from(255 - pixel[3]) / 2;
            let light = std::array::from_fn(|i| {
                let (own, part) = (u32::from(pixel[i]), tone[i]);
                pixel[i] = (own * part.min(256) / 256) as u8;
                ((own + grey) * part.saturating_sub(256) / 256) as u16
            });
            add(pixel, light);
        });
    }

    /// The part of a gauge that this would fill or take, over a gauge that is
    /// `area` when full.
    pub(super) fn gauge_change(
        &mut self,
        [x, y, w, h]: Box2,
        [value, max]: [u16; 2],
        change: i32,
        part: f32,
    ) {
        let max = i32::from(max.max(1));
        let now = i32::from(value).min(max);
        let then = (now + change).clamp(0, max);
        let [from, to] = [now.min(then), now.max(then)].map(|v| w * v / max);
        if from < to {
            let color = if now < then { 0x00ff6e } else { 0xff5a00 };
            self.rect([x + from, y, to - from, h], color, (255. * part) as u8);
        }
    }

    /// Light the cards of a page that has everything else on it.
    pub(super) fn light_cards(&mut self, cards: Vec<(Box2, Shine)>) {
        let mut ends = [1280, 720, 0, 0];
        for ([x, y, w, h], _) in &cards {
            let room = w / 10;
            ends[0] = ends[0].min(x - room).max(0);
            ends[1] = ends[1].min(y - room).max(0);
            ends[2] = ends[2].max(x + w + room).min(1280);
            ends[3] = ends[3].max(y + h + room).min(720);
        }
        let [l, t, r, b] = ends;
        if l >= r || t >= b {
            return;
        }
        let area = [l, t, r - l, b - t];
        let under = self.canvas.copy(area);
        self.draw_shines(&cards);
        self.shines = Some(Shines {
            cards,
            drawn: self.care_light,
            area,
            under,
        });
    }

    /// Give the cards the light they have now.
    pub(super) fn step_shines(&mut self, since: u64) {
        let Some(mut shines) = self.shines.take() else {
            return;
        };
        if shines.drawn != self.care_light {
            shines.drawn = self.care_light;
            self.canvas.put(shines.area, &shines.under);
            self.draw_shines(&shines.cards);
            self.patched(shines.area, since);
        }
        self.shines = Some(shines);
    }

    pub(super) fn draw_shines(&mut self, cards: &[(Box2, Shine)]) {
        for &(card, shine) in cards {
            match shine {
                Shine::Picked { small: false } => {
                    let light = self.care_light.glow;
                    self.light_frame(card, 77., light, |x, y| frame(x, y, true));
                }
                Shine::Picked { small: true } => {
                    self.light_frame(card, 70., self.care_light.glow, small_light);
                }
                Shine::Caster { small: false } => {
                    self.light_frame(card, 77., 1., |x, y| frame(x, y, false));
                }
                // This one is not light, but painted around the card.
                Shine::Caster { small: true } => {
                    let [x, y, w, h] = card;
                    for (out, color) in [(4, 0xccff77), (2, 0xeeff44)] {
                        for edge in [
                            [x - out, y - out, w + 2 * out, 2],
                            [x - out, y + h + out - 2, w + 2 * out, 2],
                            [x - out, y - out, 2, h + 2 * out],
                            [x + w + out - 2, y - out, 2, h + 2 * out],
                        ] {
                            self.rect(edge, color, 255);
                        }
                    }
                }
                Shine::Flash { faded, small } => {
                    let part = if faded { 0.5 } else { 1. };
                    let color = flash(self.care_light.step).map(|c| c * part);
                    self.light_card(card, color, small);
                }
            }
        }
    }

    fn light_frame(
        &mut self,
        card: Box2,
        across: f32,
        light: f32,
        shape: impl Fn(f32, f32) -> f32,
    ) {
        let [x, y, w, h] = card;
        let room = w / 10;
        let [l, t, wide, high] = self.canvas.place(card).map(|v| v as f32);
        let texel = wide / across;
        // Inside, the frame is as wide as the line it covers, to the pixel.
        // Its sides are not all alike at every size of the window.
        let edge = card_edge(card);
        let [il, it, iw, ih] = self
            .canvas
            .place([x + edge, y + edge, w - 2 * edge, h - 2 * edge])
            .map(|v| v as f32);
        let lines = [il - l, l + wide - il - iw, it - t, t + high - it - ih];
        let steps = |out: f32, line: f32| out / if out < 0. { line.max(1.) } else { texel };
        let around = [x - room, y - room, w + 2 * room, h + 2 * room];
        self.each_pixel(around, |px, py, pixel| {
            let [px, py] = [px as f32 + 0.5, py as f32 + 0.5];
            let across = steps(l - px, lines[0]).max(steps(px - l - wide, lines[1]));
            let down = steps(t - py, lines[2]).max(steps(py - t - high, lines[3]));
            let light = light * shape(across, down);
            if light > 0. {
                add(pixel, FRAME.map(|c| (c * light + 0.5) as u16));
            }
        });
    }

    /// The game lights a card through the picture that is its background.
    fn light_card(&mut self, card: Box2, color: [f32; 3], small: bool) {
        if color == [0.; 3] {
            return;
        }
        let [l, t, w, h] = self.canvas.place(card);
        let Some(mut light) = Pixmap::new(w.max(1) as u32, h.max(1) as u32) else {
            return;
        };
        let painted = self.art.sprite(
            &mut light,
            "partypanel",
            2,
            u16::from(small),
            [0, 0, w, h],
            1.,
        );
        self.each_pixel(card, |x, y, pixel| {
            let at = 4 * ((y - t).min(h - 1) * w + (x - l).min(w - 1)) as usize;
            let value = if painted { light.data()[at] } else { 160 };
            let value = f32::from(value);
            add(pixel, color.map(|c| (c * value + 0.5) as u16));
        });
    }

    fn each_pixel(&mut self, area: Box2, mut change: impl FnMut(i32, i32, &mut [u8])) {
        let [x, y, w, h] = self.canvas.place(area);
        let width = self.canvas.width() as i32;
        let (l, r) = (x.clamp(0, width), (x + w).clamp(0, width));
        let rows = self.canvas.data_mut().chunks_exact_mut(4 * width as usize);
        for (py, row) in (0..)
            .zip(rows)
            .skip(y.max(0) as usize)
            .take((h + y.min(0)).max(0) as usize)
        {
            let pixels = row[4 * l as usize..4 * r as usize].chunks_exact_mut(4);
            for (px, pixel) in (l..).zip(pixels) {
                change(px, py, pixel);
            }
        }
    }
}

impl Care {
    pub(super) fn change(&self, cell: crate::stock::Cell) -> [i32; 2] {
        let mine = self.changes.iter().find(|(at, _)| *at == cell);
        mine.map_or([0; 2], |(_, change)| *change)
    }
}

impl Shine {
    pub(super) fn caster(grid: &crate::stock::Stock) -> Self {
        Self::Caster {
            small: grid.compact,
        }
    }
    pub(super) fn picked(grid: &crate::stock::Stock) -> Self {
        Self::Picked {
            small: grid.compact,
        }
    }
    pub(super) fn flash(grid: &crate::stock::Stock, faded: bool) -> Self {
        Self::Flash {
            faded,
            small: grid.compact,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stock::{Cell, Stock};

    const CARD: Box2 = [6, 250, 124, 80];

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.03)
    }

    #[test]
    fn the_flash_goes_from_green_white_to_cyan_and_then_out() {
        // As read from the lower screen, two ticks to a step.
        for (step, color) in [
            (1, [0.487, 0.855, 0.689]),
            (4, [0.320, 0.877, 0.792]),
            (8, [0.094, 0.904, 0.931]),
            (10, [0., 0.919, 0.999]),
            (12, [0., 0.712, 0.781]),
            (14, [0., 0.506, 0.550]),
            (15, [0.; 3]),
            (99, [0.; 3]),
        ] {
            assert!(near(flash(step), color), "{step}: {:?}", flash(step));
        }
    }

    #[test]
    fn the_frame_is_two_pixels_wide_and_fades_out_past_that() {
        // On the first pixel of the card and the one before it, then outwards.
        let lights = [-0.5, 0.5, 1.5, 2.5, 3.5, 4.5, 5.5].map(|out| frame(out, -9., true));
        assert_eq!(lights, [1., 1., 0.667, 0.533, 0.333, 0.133, 0.]);
        assert_eq!(frame(-1.5, -9., true), 0.);
        assert_eq!(frame(1.5, -9., false), 0.);
        assert!(frame(3., 3., true) < frame(3., 0., true));
    }

    #[test]
    fn the_frame_leaves_nothing_of_the_dark_line_around_a_card() {
        for (zoom, card) in [1., 1.25, 1.5, 2., 2.37, 3.]
            .into_iter()
            .flat_map(|zoom| [(zoom, CARD), (zoom, [134, 250, 124, 44])])
        {
            let mut ui = Ui::new(None, 16. / 9.).unwrap();
            ui.density(zoom);
            ui.update(&View::Hidden, 1, None);
            ui.care_light.glow = 1.;
            let [x, y, w, h] = card;
            let edge = card_edge(card);
            ui.rect(card, 0x101410, 255);
            ui.rect(
                [x + edge, y + edge, w - 2 * edge, h - 2 * edge],
                0xffffff,
                255,
            );
            ui.draw_shines(&[(card, Shine::Picked { small: false })]);
            let [l, t, wide, high] = ui.canvas.place(card).map(|v| v as usize);
            let across = ui.canvas.width() as usize;
            let dark = (t..t + high)
                .flat_map(|y| (l..l + wide).map(move |x| 4 * (y * across + x)))
                .filter(|&i| ui.canvas.data()[i + 1] < 200)
                .count();
            assert_eq!(dark, 0, "{zoom} {card:?}");
            // And none of the light is on the panel inside of it.
            let [l, t, wide, high] = ui
                .canvas
                .place([x + edge, y + edge, w - 2 * edge, h - 2 * edge])
                .map(|v| v as usize);
            for (x, y) in [(l, t), (l + wide - 1, t + high - 1)] {
                let i = 4 * (y * across + x);
                assert_eq!(ui.canvas.data()[i..i + 4], [255; 4], "{zoom} {card:?}");
            }
        }
    }

    #[test]
    fn a_small_card_has_a_weak_light_all_over() {
        assert_eq!(small_light(-20., -9.), SMALL);
        assert_eq!(small_light(-0.1, -0.1), SMALL);
        assert!(small_light(0.5, -9.) < 0.5 * SMALL);
        assert_eq!(small_light(4.5, -9.), 0.);
        // What that is on black when the light is down, as read from the game.
        let low = FRAME.map(|c| (c * SMALL * 0.5) as u8);
        assert_eq!(low, [17, 34, 4]);
    }

    #[test]
    fn added_light_is_never_stronger_than_the_opacity() {
        for alpha in [0, 60, 128, 200, 255u8] {
            for light in [[0; 3], [16, 32, 5], [119, 238, 34], [0, 255, 255]] {
                let mut pixel = [alpha / 2, alpha / 3, alpha, alpha];
                let before = pixel;
                add(&mut pixel, light);
                assert!(pixel[..3].iter().all(|c| *c <= pixel[3]));
                assert!(pixel.iter().zip(before).all(|(now, was)| *now >= was));
            }
        }
        // On the grey between the cards, as the lower screen has it.
        let mut pixel = [0; 4];
        add(&mut pixel, [119, 238, 34]);
        assert_eq!(pixel, [246, 255, 161, 255]);
    }

    fn page(phase: u32, light: Light) -> Ui {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        ui.care_light = light;
        ui.rect([0, 216, 520, 504], 0x808080, 200);
        let shine = if phase == 19 {
            Shine::Flash {
                faded: false,
                small: false,
            }
        } else {
            Shine::Picked { small: phase == 9 }
        };
        ui.light_cards(vec![
            (CARD, shine),
            ([390, 250, 124, 80], Shine::Caster { small: phase == 9 }),
        ]);
        ui
    }

    #[test]
    fn the_light_changes_without_painting_the_rest() {
        for phase in [8, 9, 19] {
            let at = |n: u32| Light {
                glow: 0.5 + 0.05 * n as f32,
                step: n,
            };
            let mut ui = page(phase, at(1));
            for n in [2, 7, 10, 1] {
                ui.care_light = at(n);
                let since = ui.revision;
                ui.step_shines(since);
                assert_eq!(ui.revision, since + 1);
                assert!(ui.canvas.data() == page(phase, at(n)).canvas.data());
                // And not again for the same light.
                ui.step_shines(since + 1);
                assert_eq!(ui.revision, since + 1);
            }
        }
    }

    #[test]
    fn a_card_taken_up_and_an_empty_slot_are_as_green_as_the_picked_one() {
        let hero = crate::pages::Hero {
            species: 1,
            smirk: false,
            ailments: 0,
            unit: 1,
            name: "Fuxi".into(),
            hp: 20,
            max_hp: 60,
            mp: 54,
            max_mp: 54,
            level: 2,
        };
        for compact in [false, true] {
            let card = |selected, source, unit| {
                let mut ui = Ui::new(None, 16. / 9.).unwrap();
                let mut stock = crate::ui::camp::tests::recipients_fixture().stock;
                stock.compact = compact;
                stock.dimmed = 0;
                [stock.selected, stock.source] = [selected, source];
                ui.roster_card(&stock, Cell::Stock(0), CARD, unit, false);
                ui.canvas.data().to_vec()
            };
            let this = Some(Cell::Stock(0));
            for unit in [Some(&hero), None] {
                let plain = card(None, None, unit);
                let picked = card(this, None, unit);
                assert!(picked != plain);
                assert!(card(None, this, unit) == picked);
            }
            // Not whoever has the turn. That one only has a frame.
            let mut stock = crate::ui::camp::tests::recipients_fixture().stock;
            (stock.compact, stock.dimmed) = (compact, 0);
            (stock.selected, stock.source) = (None, this);
            stock.care.as_mut().unwrap().caster = this;
            let mut ui = Ui::new(None, 16. / 9.).unwrap();
            ui.roster_card(&stock, Cell::Stock(0), CARD, Some(&hero), false);
            assert!(ui.canvas.data() == card(None, None, Some(&hero)));
        }
    }

    #[test]
    fn the_light_on_the_stock_comes_and_goes_and_waits_while_the_cards_move() {
        use crate::status::{Status, Turn};
        let light = |glow| Light { glow, step: 0 };
        let mut page = Status::recipients(&crate::ui::camp::tests::recipients_fixture());
        page.tag = "summon";
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        ui.care_light = light(0.5);
        ui.update(&View::Status(page.clone()), 1, None);
        assert!(ui.shines.is_some());
        let dark = ui.layer().data().to_vec();
        ui.care_light = light(1.);
        ui.update(&View::Status(page.clone()), 2, None);
        assert!(ui.damage.is_some() && ui.layer().data() != dark);
        page.tag = "status_transition";
        page.turn = Some(Turn {
            tab: 1,
            back: false,
            to: None,
        });
        let view = View::Status(page);
        ui.tabs.sample(&view, 3);
        ui.update(&view, 3, None);
        assert!(ui.shines.is_none());
    }

    #[test]
    fn only_the_picked_card_is_green_and_none_is_while_it_works() {
        let hero = crate::pages::Hero {
            species: 1,
            smirk: false,
            ailments: 0,
            unit: 1,
            name: "Fuxi".into(),
            hp: 20,
            max_hp: 60,
            mp: 54,
            max_mp: 54,
            level: 2,
        };
        let card = |phase, selected, change, compact| {
            let mut ui = Ui::new(None, 16. / 9.).unwrap();
            let stock = Stock {
                materials: 0,
                page: 0,
                compact,
                capacity: 8,
                party: [None; 3],
                order: vec![Some(1)],
                selected: Some(Cell::Stock(selected)),
                recipients: Some(1 << 4),
                dimmed: 0,
                source: None,
                sort: None,
                phase,
                care: Some(Care {
                    caster: None,
                    changes: vec![(Cell::Stock(0), [change, 0])],
                }),
            };
            ui.roster_card(&stock, Cell::Stock(0), CARD, Some(&hero), false);
            ui.canvas.data().to_vec()
        };
        for compact in [false, true] {
            let plain = card(8, 1, 0, compact);
            assert!(card(8, 0, 0, compact) != plain);
            assert!(card(19, 0, 24, compact) == plain);
            // What it would heal is on the gauge, picked or not.
            assert!(card(8, 1, 24, compact) != plain);
        }
    }
}
