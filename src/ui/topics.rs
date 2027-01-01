//! What Mido can talk about, in the place of his menu. It stays there while
//! he speaks, as it does on the lower screen.
use super::fusion::{END, LEFT, WIDE};
use super::*;
use crate::mido::{Page, ROWS};

/// The first row, and how high each is.
const TOP: i32 = 74;
const STEP: i32 = (END - TOP - 4) / ROWS as i32;
/// Where the scroll bar starts.
const BAR: i32 = LEFT + WIDE - 28;
const ORANGE: u32 = 0xf79600;

/// The place of a row. The one that is on stands out of the list.
fn place_of(i: usize, on: bool) -> Box2 {
    let y = TOP + STEP * i as i32;
    let [x, w] = [LEFT + 8, BAR - LEFT - 12];
    if on {
        [x, y - 7, w, STEP + 11]
    } else {
        [x, y, w, STEP]
    }
}

impl Ui {
    pub(super) fn topic_list(&mut self, v: &Page, lit: bool) {
        self.rect([LEFT, 20, WIDE, 36], 0, 255);
        for aside in [0, 1] {
            self.iv_name([LEFT + 14 + aside, 25, 200, 27], ORANGE, &v.heading, 0.);
        }
        let count = format!("{}/{}", v.start + v.row + 1, v.total);
        self.iv_number([LEFT + WIDE - 130, 27, 120, 22], PAPER, &count, 1.);
        self.rect([LEFT, 56, WIDE, 14], ORANGE, 255);
        self.glass([LEFT, 70, WIDE, END - 70]);
        self.rules([LEFT + 8, TOP, BAR - LEFT - 12], STEP, ROWS as i32);
        self.scroll_track([BAR, TOP + 4, 24, END - TOP - 10], v.start, ROWS, v.total);
        let spoken = v.speech().is_some();
        // None between two lines either.
        let choosing = !spoken && !v.keys.is_empty();
        for on in [false, true] {
            for i in (0..v.rows.len()).filter(|i| (lit && *i == v.row) == on) {
                let b = place_of(i, on);
                self.topic(&v.rows[i], b, on, v.unregistered[i]);
                if choosing {
                    self.hits.push((b, Intent::Move(v.start + i)));
                }
            }
        }
    }

    fn topic(&mut self, name: &str, b @ [x, y, w, h]: Box2, on: bool, new: bool) {
        let (left, top, size, tone) = if on {
            // A thin edge of light, or it would hide the names next to it.
            for ring in [2, 1] {
                let all = [x - ring, y - ring, w + 2 * ring, h + 2 * ring];
                self.rect(all, PAPER, 90);
            }
            self.rect(b, 0, 255);
            self.lit_edge([x, y + h - 5, w, 4], shop::Glint::LIST);
            self.toned("fusion", 0, 470, [x + 14, y + 12, 17, 17], 0x73df21);
            (x + 38, y + 6, 27, PAPER)
        } else {
            (x + 45, y + 7, 23, INK)
        };
        let room = x + w - 4 - left;
        if self.name_width(name, size).unwrap_or(0) > room {
            self.iv_narrow([left, top, room, size], tone, name);
        } else {
            self.iv_text([left, top, room, size], tone, name, 0.);
        }
        if new {
            self.topic_new(LEFT - 4, if on { y - 12 } else { y + 4 });
        }
    }

    /// The flag of the lists on the lower screen, its shadow first.
    fn topic_new(&mut self, x: i32, y: i32) {
        for (index, b, alpha) in [
            (141, [x + 1, y + 1, 54, 19], 0.6),
            (142, [x, y, 54, 19], 1.),
            (143, [x + 4, y + 2, 44, 16], 1.),
        ] {
            self.art
                .sprite(&mut self.canvas, "shop", 0, index, b, alpha);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(row: usize) -> Page {
        Page {
            tag: "mido_topics",
            heading: "Details".into(),
            row,
            start: 4,
            total: 18,
            rows: vec!["Skill Inheritance".into(); ROWS],
            unregistered: vec![true; ROWS],
            keys: vec![Action(Pad::B, "Back"), Action(Pad::A, "OK")],
            ..Default::default()
        }
    }

    fn at(ui: &Ui, x: i32, y: i32) -> Option<Intent> {
        let inside = |b: &Box2| x >= b[0] && x < b[0] + b[2] && y >= b[1] && y < b[1] + b[3];
        ui.hits.iter().rev().find(|(b, _)| inside(b)).map(|h| h.1)
    }

    #[test]
    fn each_topic_takes_its_own_clicks_and_the_raised_one_those_it_covers() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        ui.topic_list(&page(2), true);
        let middle = |i: i32| TOP + STEP * i + STEP / 2;
        for i in 0..ROWS {
            assert_eq!(at(&ui, 1000, middle(i as i32)), Some(Intent::Move(4 + i)));
        }
        assert_eq!(at(&ui, 1000, TOP + 2 * STEP - 3), Some(Intent::Move(6)));
        assert_eq!(at(&ui, LEFT - 20, middle(0)), None);
    }

    #[test]
    fn there_is_nothing_to_choose_while_mido_speaks() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut v = page(0);
        v.keys = vec![Action(Pad::X, "Fast-forward"), Action(Pad::A, "Next")];
        ui.topic_list(&v, true);
        assert!(!ui.hits.iter().any(|h| matches!(h.1, Intent::Move(_))));
        v.keys.clear();
        ui.hits.clear();
        ui.topic_list(&v, true);
        assert!(!ui.hits.iter().any(|h| matches!(h.1, Intent::Move(_))));
    }
}
