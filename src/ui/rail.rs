//! The buttons of the menus come in from the right one after another, and
//! close up as each slows down in its place. A row that is left goes at once.
use super::*;

/// How far a button has yet to go at each step, in pixels of the lower screen.
const WAY: [f32; 11] = [320., 265., 215., 170., 130., 95., 65., 40., 20., 5., 0.];
/// Guest display ticks from one to the next.
const STEP: i64 = 2;
/// Until the first button starts.
const LAG: i64 = 1;

/// Which row of buttons a view has.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Row {
    of: &'static str,
    count: usize,
    camp: bool,
}

impl Row {
    fn of(view: &View) -> Option<Self> {
        match view {
            View::Camp(c) if !c.targeting() && !c.labels.is_empty() => Some(Self {
                of: c.parent,
                count: c.labels.len(),
                camp: true,
            }),
            View::Mido(v) if popup::Kind::mido(v) == popup::Kind::Lobby => Some(Self {
                of: v.tag,
                count: v.rows.len(),
                camp: false,
            }),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Rail {
    row: Option<Row>,
    since: u64,
    /// It came along with its page, and the first button is ahead.
    ahead: bool,
}

impl Rail {
    /// Pass every tick. True while there is a step to repaint.
    pub(super) fn sample(&mut self, view: &View, tick: u64) -> bool {
        let row = Row::of(view);
        if row != self.row {
            self.ahead = self.row.is_none() && row.is_some_and(|row| row.camp);
            (self.row, self.since) = (row, tick);
            return row.is_some();
        }
        let last = |row: Row| LAG + STEP * (WAY.len() + row.count) as i64;
        row.is_some_and(|row| tick.saturating_sub(self.since) as i64 <= last(row))
    }

    /// How far to the right of its place button `i` is, in pixels of the
    /// lower screen. In a still picture all of them are there.
    pub(super) fn way(self, i: usize, tick: u64) -> f32 {
        if self.row.is_none() {
            return 0.;
        }
        let passed = tick.saturating_sub(self.since) as i64;
        let ahead = i64::from(self.ahead && i == 0) * STEP;
        let passed = (passed - LAG + ahead - STEP * i as i64).max(0);
        to_go(passed)
    }
}

/// The same for anything that comes in like that, by how long it has moved.
pub(super) fn to_go(passed: i64) -> f32 {
    let at = |step: i64| WAY[(step as usize).min(WAY.len() - 1)];
    // Between two steps of the lower screen it is halfway.
    let part = (passed % STEP) as f32 / STEP as f32;
    let step = passed / STEP;
    at(step) + (at(step + 1) - at(step)) * part
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camp(parent: &'static str, count: usize) -> View {
        let mut menu = super::super::camp::tests::menu_fixture();
        menu.parent = parent;
        menu.labels = vec!["Skill".into(); count];
        View::Camp(menu)
    }

    #[test]
    fn buttons_come_in_as_on_the_lower_screen() {
        let mut r = Rail::default();
        assert_eq!(r.way(0, 5), 0.);
        // With the page the first one is a step ahead of the others.
        assert!(r.sample(&camp("Camp", 8), 1284));
        for (tick, i, way) in [
            (1285, 0, 265.),
            (1287, 0, 215.),
            (1303, 0, 0.),
            (1291, 1, 215.),
            (1295, 2, 170.),
        ] {
            assert_eq!(r.way(i, tick), way, "{tick} {i}");
        }
        // Another row takes the place of one that is there.
        assert!(r.sample(&camp("Item", 3), 1426));
        for (tick, i, way) in [
            (1427, 0, 320.),
            (1433, 0, 170.),
            (1434, 0, 150.),
            (1437, 0, 95.),
            (1437, 1, 130.),
            (1447, 0, 0.),
            (1451, 2, 0.),
        ] {
            assert_eq!(r.way(i, tick), way, "{tick} {i}");
        }
        assert!(r.sample(&camp("Item", 3), 1451));
        assert!(!r.sample(&camp("Item", 3), 1470));
        assert!(!r.sample(&View::Hidden, 1471));
    }

    #[test]
    fn a_button_is_only_chosen_once_it_is_in_its_place() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        let view = camp("Item", 3);
        let mut seen = vec![];
        for tick in 1..=60 {
            ui.animation[0] |= ui.rail.sample(&view, tick);
            ui.update(&view, tick, None);
            let rows = |h: &&(Box2, Intent)| matches!(h.1, Intent::Camp(_));
            assert_eq!(ui.hits.iter().filter(rows).count(), 3);
            seen.push(ui.layer().data().to_vec());
        }
        // One tick to the next differs while they move, and no more after.
        assert!(seen[4..20].windows(2).all(|w| w[0] != w[1]));
        let mut still = Ui::new(None, 16. / 9.).unwrap();
        still.update(&view, 60, None);
        assert!(still.layer().data() == &seen[59][..]);
    }
}
