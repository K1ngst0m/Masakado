//! The keys of the lower screen in a battle. They change with what there is to
//! do: the old ones go at once, and the new ones come up one after another.
use super::*;
use crate::battle::Battle;

/// How high a key is, and how much room the row takes with its gap.
pub(super) const HIGH: i32 = 40;
/// What stays free below it.
pub(super) const FREE: i32 = 12;
pub(super) const ROOM: i32 = HIGH + 4;
/// Ticks until the first slot, once the old ones have gone. R is the second.
const BARE: i64 = 2;
/// A menu that is away for less than this has the same ones still.
const AWAY: u64 = 10;

#[derive(Default)]
pub(super) struct Strip {
    keys: Vec<Action>,
    /// When the first of them starts to come up.
    since: i64,
    /// When they were last taken away.
    left: Option<u64>,
    /// Where they are, while they show.
    area: Option<[i32; 3]>,
    /// Whether the game takes them now.
    live: bool,
}

impl Strip {
    /// Follow the keys of the page being painted.
    fn follow(&mut self, keys: &[Action], tick: u64) {
        if keys.is_empty() {
            self.area = None;
            self.left.get_or_insert(tick);
            return;
        }
        let back = self.left.take();
        let new = self.keys.is_empty() || back.is_some_and(|left| tick - left > AWAY);
        if new || self.keys != keys {
            // A new row is on its way as its page comes in.
            let wait = if new { -6 } else { BARE };
            self.since = tick as i64 + wait;
            self.keys = keys.to_vec();
        }
    }

    /// Where the keys of the last page began.
    pub(super) fn top(&self) -> Option<i32> {
        self.area.map(|[_, y, _]| y - 2)
    }

    /// Have them all there at once.
    fn settle(&mut self) {
        self.since = i64::MIN / 2;
    }

    /// Ticks since they began to come up, until all are there.
    fn risen(&self, tick: u64) -> Option<i64> {
        let ticks = tick as i64 - self.since;
        (ticks <= 2 * 6 + 7).then_some(ticks)
    }
}

impl Ui {
    /// The row of keys in this space, right below what they are for.
    pub(super) fn strip(&mut self, area: [i32; 3], b: &Battle) {
        let stop = [Action(Pad::B, "Stop Auto")];
        let keys = if b.auto {
            &stop[..]
        } else if b.strip.is_empty() {
            &b.keys
        } else {
            &b.strip
        };
        self.strip.follow(keys, self.tick);
        if area[1] < 360 {
            // At the top they would cross the whole page.
            self.strip.settle();
        }
        if !keys.is_empty() {
            self.strip.live = b.auto || !b.keys.is_empty();
            self.strip.area = Some(area);
            self.draw_strip();
        }
    }

    /// Nothing to press on this page.
    pub(super) fn no_strip(&mut self) {
        self.strip.follow(&[], self.tick);
    }

    fn draw_strip(&mut self) {
        let Some([x, y, w]) = self.strip.area else {
            return;
        };
        let keys = self.strip.keys.clone();
        let first = self.hits.len();
        self.key_rise = self.strip.risen(self.tick).map(|ticks| ticks as f32);
        self.border_keys([x, y - 1, w], &keys, Slots::Battle);
        if self.key_rise.take().is_some() {
            // They come up from behind a message, not across it.
            let top = self.clearance.message_top(self.viewport[1]);
            let from = self.keys_from;
            self.canvas.wipe([from, top, x + w - from, 720 - top]);
        }
        if !self.strip.live {
            self.hits.truncate(first);
        }
    }

    /// Bring them up while the rest of the page stays as it is.
    pub(super) fn step_strip(&mut self, since: u64) {
        let Some([x, y, w]) = self.strip.area else {
            return;
        };
        // One more, to leave them where they stay.
        if self.strip.risen(self.tick.saturating_sub(1)).is_none() {
            return;
        }
        // Only what is under them: the enemies to pick from are to the left.
        let from = self.keys_from - 2;
        let area = [from, y, x + w - from, 720 - y];
        self.canvas.wipe(area);
        self.hits
            .retain(|(b, hit)| !matches!(hit, Intent::Key(_)) || b[0] < from || b[1] < y);
        self.draw_strip();
        self.patched(area, since);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: [Action; 4] = [
        Action(Pad::R, "Auto"),
        Action(Pad::X, "Effects"),
        Action(Pad::B, "Back"),
        Action(Pad::A, "OK"),
    ];

    fn list() -> Battle {
        Battle {
            mode: 1,
            commands: ["Skill", "Swap", "Flee", "Next"].map(String::from).to_vec(),
            keys: LIST.to_vec(),
            strip: LIST.to_vec(),
            ..Default::default()
        }
    }

    fn pressed(ui: &Ui) -> Vec<Pad> {
        let key = |(_, hit): &(Box2, Intent)| match hit {
            Intent::Key(pad) => Some(*pad),
            _ => None,
        };
        ui.hits.iter().filter_map(key).collect()
    }

    #[test]
    fn the_keys_of_a_battle_are_those_of_the_lower_screen() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        let menu = list();
        let mut tick = 1;
        let mut run = |ui: &mut Ui, b: &Battle| {
            for _ in 0..40 {
                ui.update(&View::Battle(b.clone()), tick, None);
                tick += 1;
            }
        };
        run(&mut ui, &menu);
        let mut keys = pressed(&ui);
        keys.sort_by_key(|k| k.bits());
        assert_eq!(keys, [Pad::A, Pad::B, Pad::R, Pad::X]);
        // All of them below the help, inside the screen.
        for (b, _) in ui.hits.iter().filter(|h| matches!(h.1, Intent::Key(_))) {
            assert!(b[1] == 668 && b[1] + b[3] <= 720 && b[0] >= 700, "{b:?}");
        }
        // Stepped along, it ends as if it were painted at once.
        let stepped = ui.canvas.data().to_vec();
        ui.previous = View::Hidden;
        run(&mut ui, &menu);
        assert!(stepped == ui.canvas.data());

        // As a target is picked they stay for a moment, and take nothing.
        let mut wait = list();
        wait.mode = 18;
        wait.commands.clear();
        wait.keys.clear();
        run(&mut ui, &wait);
        assert!(pressed(&ui).is_empty());
        let shown = |ui: &Ui| {
            let at = 4 * (1280 * 690 + 1000);
            ui.canvas.data()[at..].chunks(4).take(200).any(|p| p[3] > 0)
        };
        assert!(shown(&ui));
        // Nothing to press while the move plays.
        wait.mode = 30;
        wait.strip.clear();
        run(&mut ui, &wait);
        assert!(!shown(&ui));
    }

    #[test]
    fn coming_up_they_leave_the_rest_of_the_page() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        let mut b = list();
        b.mode = 19;
        b.commands.clear();
        b.keys = LIST[2..].to_vec();
        b.strip = b.keys.clone();
        ui.update(&View::Battle(b.clone()), 1, None);
        // Beside them, and over them on the way up.
        let mark = [900, 670, 40, 30];
        ui.rect(mark, 0x123456, 255);
        let before = ui.canvas.copy(mark);
        for tick in 2..40 {
            ui.update(&View::Battle(b.clone()), tick, None);
        }
        assert!(ui.canvas.copy(mark) == before);
        assert_eq!(pressed(&ui).len(), 2);

        // The effects have theirs at the top, there at once.
        b.mode = 2;
        ui.update(&View::Battle(b.clone()), 40, None);
        let page = ui.canvas.data().to_vec();
        for tick in 41..80 {
            ui.update(&View::Battle(b.clone()), tick, None);
        }
        assert!(page == ui.canvas.data());
    }

    #[test]
    fn a_row_with_auto_has_the_frames_beside_it() {
        let drawn = |keys: &[Action]| {
            let mut ui = Ui::new(None, 16. / 9.).unwrap();
            ui.border_keys([702, 667, 531], keys, Slots::Battle);
            // In the middle of each slot, from that of L on.
            let at = |i: i32| (702 + 106 * i + 53) as u32;
            let pixel = |i| ui.canvas.pixel(at(i), 690).unwrap().alpha() > 0;
            ((-1..5).map(pixel).collect::<Vec<_>>(), ui.hits)
        };
        let (shown, hits) = drawn(&LIST);
        assert_eq!(shown, [true; 6]);
        assert_eq!(hits.len(), 4);
        // Auto is where it was without them.
        assert_eq!(hits[0].0[0], 702);
        // Enemies to pick from are there when it is gone.
        let (shown, hits) = drawn(&LIST[2..]);
        assert_eq!(shown, [false, false, false, false, true, true]);
        assert_eq!(hits.len(), 2);
    }

    #[test]
    fn new_keys_never_cross_a_message() {
        for height in [720, 768, 800] {
            let mut ui = Ui::new(None, 1280. / height as f32).unwrap();
            let mut b = list();
            let run = |ui: &mut Ui, b: &Battle, ticks: std::ops::Range<u64>| {
                for tick in ticks {
                    ui.show_info();
                    ui.update(&View::Battle(b.clone()), tick, None);
                }
            };
            run(&mut ui, &b, 1..60);
            b.keys.remove(2);
            b.strip = b.keys.clone();
            // The message begins at the 220th of 240 lines.
            let top = 720 - height + height * 220 / 240;
            let drawn = |ui: &Ui, rows: std::ops::Range<i32>| {
                let area = [702, rows.start, 531, rows.end - rows.start];
                ui.canvas.copy(area).chunks(4).any(|p| p[3] > 0)
            };
            for tick in 60..100 {
                run(&mut ui, &b, tick..tick + 1);
                assert!(!drawn(&ui, top..720), "{height} {tick}");
                // Nor do they wait with an edge above it.
                if tick < 62 {
                    assert!(!drawn(&ui, top - 40..top), "{height} {tick}");
                }
            }
            assert!(drawn(&ui, top - 40..top));
            assert_eq!(pressed(&ui).len(), 3);
            // Without a message the edge of the screen is the end.
            assert_eq!(Ui::new(None, 1.6).unwrap().clearance.message_top(800), 720);
        }
    }

    #[test]
    fn new_keys_come_up_from_the_left_after_the_old_ones() {
        let mut strip = Strip::default();
        strip.follow(&LIST, 100);
        assert_eq!(strip.risen(100), Some(6));
        assert_eq!(strip.risen(130), None);
        strip.follow(&LIST, 140);
        assert_eq!(strip.risen(140), None);
        // Others: the row is bare first.
        strip.follow(&LIST[2..], 200);
        assert_eq!(strip.risen(200), Some(-BARE));
        assert!((0..40).all(|n| strip.risen(200 + n).is_some() == (n < 22)));
        // The next member's menu has the same ones.
        strip.follow(&[], 300);
        strip.follow(&LIST[2..], 302);
        assert_eq!(strip.risen(302), None);
        strip.follow(&[], 300);
        strip.follow(&LIST[2..], 400);
        assert!(strip.risen(400).is_some());
    }
}
