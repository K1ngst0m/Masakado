//! The points of a new level, given out on the game's own page. That page
//! counts them up by itself, so it stays as it is. What only the lower screen
//! has goes where the page has room: the row of the cursor, the points left,
//! what a stat does and the keys.
use super::*;
use crate::pages::Level;

/// Ticks they take to come in, and to go.
pub(super) const IN: u8 = 10;
/// What the game draws is on its screen this many ticks later.
const LATER: u8 = 2;
/// The points left stand beside his name, where the App Points come next.
pub(super) const BESIDE: [i32; 2] = [508, 312];

/// The line around what the cursor is on.
const EDGE: u32 = 0x8fdf29;

/// How far the parts are in.
#[derive(Default)]
pub(super) struct Allot {
    wait: u8,
    /// The cursor with what belongs to it, and the points left, which stay
    /// up during the question.
    row: u8,
    left: u8,
    /// Ticks since the latter are all in.
    settled: u8,
    last: Option<Level>,
}

impl Allot {
    /// Whether something moves. On a wide screen the plates come to the middle
    /// first, and the cursor when they are there.
    fn step(&mut self, view: &View, wide: bool) -> bool {
        let mut changed = false;
        let (row, left) = match view {
            View::Level(v) => {
                // What was painted since has those of before, and the page is
                // not painted again by itself.
                changed = self.last.as_ref().is_some_and(|last| last != v);
                self.last = Some(v.clone());
                if self.wait < LATER {
                    self.wait += 1;
                    return changed;
                }
                (!wide || self.settled > LATER, true)
            }
            View::Allot(v, _) if self.last.is_some() => (false, v.asks),
            _ => {
                let was = self.row > 0 || self.left > 0;
                *self = Self::default();
                return was;
            }
        };
        self.settled = match self.left {
            IN => (self.settled + 1).min(LATER + 1),
            _ => 0,
        };
        let mut moves = changed;
        for (at, on) in [(&mut self.row, row), (&mut self.left, left)] {
            let to = if on {
                (*at + 1).min(IN)
            } else {
                at.saturating_sub(1)
            };
            moves |= to != *at;
            *at = to;
        }
        moves
    }
}

/// Quick at first, and slower to its place, like the bars of the game.
pub(super) fn ease(at: u8) -> f32 {
    let rest = 1. - f32::from(at) / f32::from(IN);
    1. - rest * rest
}

/// Where the game's own pixels are on the canvas.
#[derive(Clone, Copy)]
struct Own(i32);

impl Own {
    /// On a wider screen its plates move into the middle.
    fn x(self, x: f32) -> i32 {
        (x * 3.2).round() as i32
    }

    fn y(self, y: f32) -> i32 {
        let h = self.0 as f32;
        (y * h / 240. - (h - 720.) / 2.).round() as i32
    }

    fn area(self, [l, t, r, b]: [f32; 4]) -> Box2 {
        let ([l, r], [t, b]) = ([l, r].map(|v| self.x(v)), [t, b].map(|v| self.y(v)));
        [l, t, r - l, b - t]
    }

    /// A row of stats up to its cell, between the ones above and below.
    fn row(self, j: usize) -> Box2 {
        let top = 115. + 16. * j as f32;
        self.area([0., top, 179.8, top + 15.8])
    }
}

impl Ui {
    pub(super) fn step_allot(&mut self, view: &View) {
        self.hints_changed |= self.allot.step(view, self.viewport[0] > 1280);
        crate::projection::gather(ease(self.allot.left));
    }

    /// What stands on the game's page while points are given out.
    pub(super) fn points(&mut self) {
        let Some(v) = self.allot.last.take() else {
            return;
        };
        let own = Own(self.viewport[1]);
        self.points_left(&v);
        let part = ease(self.allot.row);
        if part > 0. {
            self.points_row(own, &v, part);
            self.points_help(own, &v, part);
            let line = own.y(219.);
            let y = (line + (own.y(240.) - line - 46) / 2).min(676);
            let down = ((1. - part) * 70.).round() as i32;
            let [l, r] = [204., 398.].map(|x| own.x(x));
            self.border_keys([l, y + down, r - l], &v.keys, Slots::Four);
        }
        if self.allot.row < IN {
            self.hits.clear();
        }
        self.allot.last = Some(v);
    }

    /// Under the face on the page, and above the question.
    pub(super) fn page_answers(&mut self, rows: &[String], row: usize) {
        let (w, step) = (270, 50);
        let end = Own(self.viewport[1]).y(180.) - 14;
        let labels: Vec<_> = rows.iter().map(|s| vec![s.as_str()]).collect();
        let y = end - step * rows.len() as i32;
        self.answer_rows(&labels, row, [1258 - w, y, w, step], false);
    }

    fn points_left(&mut self, v: &Level) {
        let part = ease(self.allot.left);
        if part <= 0. {
            return;
        }
        let h = self.viewport[1];
        let top = (720 - h) / 2;
        let ([x, w], tall) = (BESIDE, 29);
        // It comes from above, as his name does.
        let up = ((1. - part) * 70.).round() as i32;
        let y = top + h * 23 / 240 - tall / 2 - up;
        self.rect([x, y, w, tall], 0xffa400, 255);
        self.result_label(133, [x + 12, y + 3, 188, 24], "Remaining", 0);
        let field = [x + 216, y + 2, w - 218, tall - 4];
        self.rect(field, 0xffffff, 255);
        let text = format!("{} / {}", v.left, v.total);
        self.iv_number([field[0], y + 3, field[2], 23], 0, &text, 0.5);
    }

    fn points_row(&mut self, own: Own, v: &Level, part: f32) {
        let j = v.row;
        let [x, y, w, h] = own.row(j);
        let ends = own.x(34.);
        let value = own.x(64.);
        // Around the bar, which has its shadow in the lower line.
        for [top, tall] in [[y, own.y(117.8) - own.y(115.)], [y + h - 6, 6]] {
            self.rect([x, top, w, tall], 0, 255);
        }
        self.rect([x, y, value - x, h], 0, 255);
        self.rect([x, y, w, 2], EDGE, 255);
        self.rect([x, y + h - 2, w, 2], EDGE, 255);
        self.rect([x + w - 2, y, 2, h], EDGE, 255);
        // The cell hangs a little lower than its bar.
        let top = 116.8 + 16. * j as f32;
        let [x2, y2, w2, h2] = own.area([180.4, top, 216.4, top + 15.8]);
        for side in [
            [x2, y2, w2, 2],
            [x2, y2 + h2 - 2, w2, 2],
            [x2, y2, 2, h2],
            [x2 + w2 - 2, y2, 2, h2],
        ] {
            self.rect(side, EDGE, 255);
        }
        let middle = y + h / 2;
        let name = ["St", "Dx", "Ma", "Ag", "Lu"][j];
        self.result_label(
            170 + j as u16,
            [own.x(15.), middle - 20, 38, 38],
            name,
            0xb2ff40,
        );
        self.points_number(own, j, v.new[j], v.new[j] != v.old[j]);
        for (x, index, sign) in [(own.x(29.5), 279, "<"), (value - 17, 278, ">")] {
            self.result_label(index, [x, middle - 13, 13, 26], sign, 0xffffff);
        }
        self.wipe([x, y, x2 + w2 - x, y2 + h2 - y], part);
        for j in 0..5 {
            let area = own.row(j);
            self.hits.push((area, Intent::Stat(j, Pad::empty())));
            let [_, y, _, h] = area;
            let middle = (ends + value) / 2;
            for (l, r, dir) in [
                (ends - 12, middle - 10, Pad::LEFT),
                (middle + 10, value + 12, Pad::RIGHT),
            ] {
                self.hits.push(([l, y, r - l, h], Intent::Stat(j, dir)));
            }
        }
    }

    /// In the digits of the other rows, right where the game has its own.
    fn points_number(&mut self, own: Own, j: usize, number: u16, changed: bool) {
        let ink = if changed {
            [0.447, 0.878, 0.153, 1.]
        } else {
            [1.; 4]
        };
        let top = 118. + 16. * j as f32;
        let text = number.to_string();
        let Some(sheet) = self.art.bars(1) else {
            let ink = if changed { 0xaaff42 } else { 0xffffff };
            let area = own.area([34., top, 55., top + 12.]);
            return self.iv_number(area, ink, &text, 1.);
        };
        for (i, digit) in text.bytes().rev().enumerate() {
            let digit = f32::from(digit - b'0');
            let (x, y) = (7. * (digit % 5.), 12. * (digit / 5.).floor());
            let left = 48. - 7. * i as f32;
            let [l, t, w, h] = own.area([left, top, left + 7., top + 12.]);
            let part = [x, y, 7., 12.].map(|v| v as u32);
            let Some(mut picture) = sheet.crop(part[0], part[1], part[2], part[3]) else {
                continue;
            };
            for px in picture.data_mut().as_chunks_mut::<4>().0 {
                for (v, ink) in px.iter_mut().zip(ink) {
                    *v = (f32::from(*v) * ink).round() as u8;
                }
            }
            crate::iv_art::blit(&mut self.canvas, &picture, [l, t, w, h], 1.);
        }
    }

    /// Leave only this much of an area, from its left. It grows out from there.
    fn wipe(&mut self, [x, y, w, h]: Box2, part: f32) {
        let left = x + (w as f32 * part).round() as i32;
        let area = self.canvas.place([left, y, x + w - left, h]);
        let [x, y, w, h] = area.map(|v| v.max(0) as usize);
        let pitch = self.canvas.width() as usize * 4;
        for row in self.canvas.data_mut().chunks_mut(pitch).skip(y).take(h) {
            let end = (x + w) * 4;
            row[(x * 4).min(pitch)..end.min(pitch)].fill(0);
        }
    }

    /// Beside the affinities, over the cells of the changes.
    fn points_help(&mut self, own: Own, v: &Level, part: f32) {
        let [x, y, w, h] = own.area([165., 91., 264., 112.]);
        // Framed like the plate with the experience he needs.
        self.rect([x + 2, y + 2, w, h], 0, 90);
        self.rect([x, y, w, h], 0x6e6e72, 255);
        self.rect([x + 3, y + 3, w - 6, h - 6], 0xffffff, 255);
        let lines = v.help.iter().filter(|s| !s.is_empty());
        let line_h = (h - 10) / 2;
        let first = y + (h - line_h * lines.clone().count() as i32) / 2;
        for (i, line) in lines.enumerate() {
            let top = first + i as i32 * line_h;
            self.iv_text([x + 12, top + 1, w - 22, line_h - 2], 0, line, 0.);
        }
        self.wipe([x, y, w + 2, h + 2], part);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats(asks: bool) -> Level {
        Level {
            asks,
            help: Default::default(),
            keys: vec![Action(Pad::B, "Reset")],
            row: 2,
            left: 5,
            total: 5,
            old: [7; 7],
            new: [7; 7],
        }
    }

    #[test]
    fn it_comes_in_and_goes_a_step_at_a_time() {
        let mut parts = Allot::default();
        let (level, plain) = (View::Level(stats(false)), View::Allot(stats(false), None));
        let asks = View::Allot(stats(true), None);
        // The message before has none of it.
        assert!(!parts.step(&plain, false) && parts.last.is_none());
        for _ in 0..LATER {
            assert!(!parts.step(&level, false));
        }
        for at in 1..=IN {
            assert!(parts.step(&level, false));
            assert_eq!((parts.row, parts.left), (at, at));
        }
        assert!(!parts.step(&level, false));
        // The question takes the cursor only.
        for at in (0..IN).rev() {
            assert!(parts.step(&asks, false));
            assert_eq!((parts.row, parts.left), (at, IN));
        }
        assert!(!parts.step(&asks, false));
        // No brings it back at once, and Yes ends all of it.
        assert!(parts.step(&level, false) && parts.row == 1);
        parts.step(&asks, false);
        for at in (0..IN).rev() {
            assert!(parts.step(&plain, false));
            assert_eq!((parts.row, parts.left), (0, at));
        }
        assert!(!parts.step(&plain, false));
        assert!(!parts.step(&View::Hidden, false) && parts.last.is_none());
    }

    #[test]
    fn a_point_shows_without_another_button() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        let mut tick = 0;
        // As in play: the view is that of the frame before.
        let mut before = View::Hidden;
        let mut pass = |ui: &mut Ui, view: &View| {
            tick += 1;
            ui.step_allot(&before);
            ui.update(view, tick, None);
            before = view.clone();
        };
        let mut level = stats(false);
        for _ in 0..40 {
            pass(&mut ui, &View::Level(level.clone()));
        }
        (level.left, level.new[2]) = (4, 8);
        for _ in 0..3 {
            pass(&mut ui, &View::Level(level.clone()));
        }
        let shown = ui.canvas.data().to_vec();
        ui.hints_changed = true;
        pass(&mut ui, &View::Level(level));
        assert!(shown == ui.canvas.data());
    }

    #[test]
    fn its_rows_and_keys_can_be_used_once_they_are_in() {
        for aspect in [1.6, 16. / 9., 21. / 9.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            let view = View::Level(stats(false));
            let mut tick = 0;
            let mut pass = |ui: &mut Ui, view: &View| {
                tick += 1;
                ui.step_allot(view);
                ui.update(view, tick, None);
            };
            let more = if aspect > 2. { IN + LATER + 1 } else { 0 };
            for _ in 0..LATER + IN - 1 + more {
                pass(&mut ui, &view);
                assert!(ui.hits.is_empty());
            }
            pass(&mut ui, &view);
            let own = Own(ui.viewport[1]);
            for j in 0..5 {
                let [_, y, _, h] = own.row(j);
                let hit = |ui: &Ui, x: f32| {
                    let at = (own.x(x) as f32 / 1280., (y + h / 2) as f32 / 720.);
                    ui.hit(at, false)
                };
                assert_eq!(hit(&ui, 10.), Some(Intent::Stat(j, Pad::empty())));
                assert_eq!(hit(&ui, 32.), Some(Intent::Stat(j, Pad::LEFT)));
                assert_eq!(hit(&ui, 58.), Some(Intent::Stat(j, Pad::RIGHT)));
                assert_eq!(hit(&ui, 120.), Some(Intent::Stat(j, Pad::empty())));
                assert_eq!(hit(&ui, 230.), None);
            }
            assert!(ui.hits.iter().any(|h| h.1 == Intent::Key(Pad::B)));
            // Another click must not land on what has begun to go.
            let mut asked = stats(true);
            asked.keys.clear();
            pass(&mut ui, &View::Allot(asked, None));
            assert!(ui.hits.is_empty());
        }
    }
}
