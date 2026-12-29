use super::*;
use crate::{camp::Camp, stock::Cell};

// The expanded three-row grid, animated command and help each own a
// disjoint band. The sparse command repaint uses these same boundaries.
const TRAY: i32 = 255;
const TRAY_HEIGHT: i32 = 239;
pub(super) const COMMAND_TOP: i32 = TRAY + TRAY_HEIGHT + 2;
pub(super) const COMMAND_END: i32 = 600;
/// Where the stock, or what is equipped, begins.
pub(super) const MIDDLE: i32 = 204;
/// Where the heading ends.
pub(super) const HEADING: i32 = 57;

/// Where a row of `n` commands starts, and how far apart they are.
pub(super) fn command_columns(n: usize) -> (i32, i32) {
    let step = 161.min(1196 / n.max(1) as i32);
    (640 - step * n as i32 / 2, step)
}

fn alignment(value: i16, limit: u8) -> &'static str {
    match value {
        v if v < -i16::from(limit) => "CHAOS",
        v if v > i16::from(limit) => "LAW",
        _ => "NEUTRAL",
    }
}

#[test]
fn alignment_uses_the_signed_inclusive_neutral_range() {
    for n in [10i16, 12] {
        assert_eq!(
            [-n - 1, -n, n, n + 1].map(|v| alignment(v, n as u8)),
            ["CHAOS", "NEUTRAL", "NEUTRAL", "LAW"]
        );
    }
    assert_eq!(
        [-9, -8, 0, 8, 9].map(|v| alignment(v, 8)),
        ["CHAOS", "NEUTRAL", "NEUTRAL", "NEUTRAL", "LAW"]
    );
}

pub(super) struct Panel {
    pub(super) backdrop: Pixmap,
    /// The same with the margins outside the canvas.
    pub(super) plain: Pixmap,
    /// The same again at the size of the canvas.
    pub(super) sized: Pixmap,
    pub(super) full: Option<Pixmap>,
    keyboard: Option<Pixmap>,
    /// The title's rows, with the band under them down to the screen's edge.
    title: Option<Pixmap>,
}

impl Panel {
    pub(super) fn new(art: &crate::iv_art::Atlas, aspect: f32) -> Self {
        let (w, h) = extent(aspect);
        let mut bg = Pixmap::new(w, h).unwrap();
        bg.fill(tiny_skia::Color::from_rgba8(9, 13, 15, 255));
        art.sprite(&mut bg, "commonbg", 0, 0, [0, 0, w as i32, h as i32], 1.);
        let x = (w - 1280) / 2;
        let y = (h - 720) / 2;
        let backdrop = bg
            .clone_rect(tiny_skia::IntRect::from_xywh(x as i32, y as i32, 1280, 720).unwrap())
            .unwrap();
        Self {
            backdrop,
            plain: bg.clone(),
            sized: bg.clone(),
            keyboard: None,
            title: None,
            full: ((x | y) != 0).then_some(bg),
        }
    }
}
impl Ui {
    pub fn layer(&self) -> &Pixmap {
        if matches!(&self.previous,View::Camp(c) if c.targeting()) {
            return &self.canvas;
        }
        if matches!(
            self.previous,
            View::Camp(_)
                | View::Inventory(_)
                | View::Challenges(_)
                | View::Apps(_)
                | View::PlayLog(_)
        ) {
            if let Some(bg) = &self.panel.full {
                return bg;
            }
        }
        if matches!(self.previous, View::Title { .. }) && self.panel.full.is_some() {
            if let Some(layer) = &self.panel.title {
                return layer;
            }
        }
        if matches!(self.previous, View::Name { phase: 2, .. }) {
            if let Some(layer) = &self.panel.keyboard {
                return layer;
            }
        }
        &self.canvas
    }
    pub fn update(&mut self, view: &View, frame: u64, pad: Option<crate::desktop::Legends>) {
        // A list on its way out goes first, or it would stop halfway.
        let last;
        let view = if matches!(view, View::Camp(_)) && self.popups.going(&self.previous, frame) {
            last = self.previous.clone();
            &last
        } else {
            view
        };
        self.fade_pages(view, frame);
        let revision = self.revision;
        self.paint(view, frame, pad);
        if revision == self.revision {
            return;
        }
        if self.damage.is_none() {
            self.draw_bars();
            self.draw_hints();
        }
        self.lay_page();
        // The speech box may reach below the page, so it goes in last.
        let speech = match view {
            View::Apps(v) if self.damage.is_none() => Some(v),
            _ => None,
        };
        let Some(full) = &mut self.panel.full else {
            if let Some(v) = speech {
                self.app_speech(v);
            }
            return;
        };
        let (w, h) = (self.panel.plain.width(), self.panel.plain.height());
        let y = (h - 720) / 2;
        let full = match view {
            View::Camp(c) if c.targeting() => return,
            View::Camp(_)
            | View::Inventory(_)
            | View::Challenges(_)
            | View::Apps(_)
            | View::PlayLog(_) => {
                let sized = &self.panel.sized;
                if (full.width(), full.height()) != (sized.width(), sized.height()) {
                    *full = sized.clone();
                    self.damage = None;
                }
                full
            }
            // Hide the original white prompt beneath the keyboard, including
            // the margin outside the common 16:9 control area.
            View::Name { phase: 2, .. } => self.panel.keyboard.get_or_insert_with(|| {
                let mut layer = Pixmap::new(w, h).unwrap();
                let mut paint = Paint::default();
                paint.set_color_rgba8(10, 16, 20, 255);
                layer.fill_rect(
                    Rect::from_xywh(0., (y + 346) as f32, w as f32, h as f32).unwrap(),
                    &paint,
                    Transform::identity(),
                    None,
                );
                layer
            }),
            // The game's own line of text shows below the help otherwise.
            View::Title { .. } => {
                let zoom = self.canvas.zoom;
                let [mx, my] = [w - 1280, h - 720].map(|m| (m as f32 / 2. * zoom).round() as u32);
                let (cw, ch) = (self.canvas.width(), self.canvas.height());
                let size = (cw + 2 * mx, ch + 2 * my);
                let title = &mut self.panel.title;
                if title.as_ref().map(|t| (t.width(), t.height())) != Some(size) {
                    let mut layer = Pixmap::new(size.0, size.1).unwrap();
                    let end = ((my + ch) * size.0 * 4) as usize;
                    let [_, r, g, b] = title::BAND.to_be_bytes();
                    for pixel in layer.data_mut()[end..].chunks_exact_mut(4) {
                        pixel.copy_from_slice(&[r, g, b, 255]);
                    }
                    *title = Some(layer);
                    self.damage = None;
                }
                title.as_mut().unwrap()
            }
            _ => return,
        };
        let (cw, ch) = (self.canvas.width(), self.canvas.height());
        let w = full.width();
        let (x, y) = ((w - cw) / 2, (full.height() - ch) / 2);
        let [[l, t, r, b]] = self.damage.unwrap_or([[0, 0, cw, ch]]);
        if self.damage.is_some() {
            self.damage = Some([[l + x, t + y, r + x, b + y]]);
        }
        for row in t..b {
            let dst = (((row + y) * w + l + x) * 4) as usize;
            let src = ((row * cw + l) * 4) as usize;
            let len = ((r - l) * 4) as usize;
            full.data_mut()[dst..dst + len].copy_from_slice(&self.canvas.data()[src..src + len]);
        }
        if let Some(v) = speech {
            let below = ((y + ch) * w * 4) as usize;
            full.data_mut()[below..].copy_from_slice(&self.panel.sized.data()[below..]);
            self.app_sides(v);
            self.app_speech(v);
        }
    }
    pub(super) fn camp(&mut self, c: &Camp) {
        if c.targeting() {
            // The game switches the upper sheet from the caster to the
            // recipient. Keep that portrait and its live resistances intact.
            let party = (0..4).map(|i| c.members.iter().find(|v| v.0 == i).map(|v| &v.1));
            self.sheet_roster(party.chain(c.reserves.iter().map(Option::as_ref)), &c.stock);
            let mut lines = c.help.lines();
            self.roster_footer(
                &std::array::from_fn(|_| lines.next().unwrap_or_default().to_owned()),
                &c.keys,
            );
            if c.keys.is_empty() {
                self.hits.clear();
            }
            return;
        }
        self.heading(c.parent, c.macca, c.escort.as_ref());
        if let Some(value) = c
            .alignment
            .filter(|_| self.show_alignment && c.parent == "Camp")
        {
            self.align(
                [192, 6, 336, 44],
                GOLD,
                28.,
                alignment(value, self.neutral_limit),
                0.,
            );
        }
        // The buttons have the focus, not the cards.
        let resting = !c.labels.is_empty();
        self.band(60, "Party", None, resting);
        let mut cursor = None;
        let mut card =
            |ui: &mut Self, cell: Cell, area: Box2, unit: Option<&crate::pages::Hero>| {
                ui.roster_card(&c.stock, cell, area, unit, resting);
                if c.stock.selected == Some(cell) {
                    cursor = Some(area);
                }
                if !c.keys.is_empty() && crate::controls::focusable(&c.stock, cell) {
                    ui.hits.push((area, Intent::Roster(cell)));
                }
            };
        for i in 0..4 {
            card(
                self,
                Cell::Party(i),
                [52 + i as i32 * 300, 98, 276, 115],
                c.members.iter().find(|v| v.0 == i).map(|v| &v.1),
            );
        }
        if c.parent == "Equip" {
            self.band(217, "Equipped", None, false);
            for (i, (label, entry)) in c.labels.iter().zip(&c.loadout).enumerate() {
                let active = c.row == i;
                let x = 42 + 604 * i32::from(i >= (c.labels.len() - 4));
                let j = if i < c.labels.len() - 4 {
                    i
                } else {
                    i - (c.labels.len() - 4)
                };
                let y = 259 + 50 * j as i32;
                let b = [x, y, 592, 46];
                self.plate(b, active);
                self.align([x + 15, y, 148, 46], GOLD, 27., label, 0.);
                if let Some(item) = entry {
                    self.art.sprite(
                        &mut self.canvas,
                        "icon",
                        1,
                        item.icon,
                        [x + 166, y + 9, 28, 28],
                        1.,
                    );
                    self.align(
                        [x + 200, y, 267, 46],
                        if active { LIME } else { PAPER },
                        28.,
                        &item.name,
                        0.,
                    );
                    if let Some(power) = item.power {
                        let stat = match label.as_str() {
                            "Accessory" => "MP",
                            "Head" | "Upper Body" | "Lower Body" => "HP",
                            _ => "ATK",
                        };
                        self.align(
                            [x + 465, y, 112, 46],
                            PAPER,
                            26.,
                            &format!("{stat}  {power}"),
                            1.,
                        );
                    }
                }
                if c.stock.phase != 0 {
                    self.hits.push((b, Intent::Camp(i)));
                }
            }
        } else {
            self.band(
                217,
                "Stock",
                Some((c.stock.order.iter().flatten().count(), c.stock.capacity)),
                resting,
            );
            let bands = super::roster::stock_bands(&c.stock.order, TRAY_HEIGHT, TRAY_HEIGHT / 2);
            for (i, entry) in c.reserves.iter().enumerate() {
                let (y, step) = bands[i / 4];
                card(
                    self,
                    Cell::Stock(i),
                    [52 + (i % 4) as i32 * 300, TRAY + 2 + y, 276, step - 4],
                    entry.as_ref(),
                );
            }
        }
        if let Some(area) = cursor {
            self.roster_cursor(area);
        }
        if !c.labels.is_empty() {
            self.commands(
                &c.labels,
                c.row,
                false,
                c.stock.sort.is_none() && c.stock.phase != 0,
            );
        }
        if let Some(row) = c.stock.sort {
            self.stock_sort(c, row);
        } else {
            let help = if c.empty_relic_selected() {
                "You have no relics."
            } else if c.parent == "Burroughs"
                && c.labels.get(c.row).is_some_and(|s| s == "StreetPass")
            {
                "StreetPass is offline. DDS cannot be enabled here.\nNintendo 3DS settings do not apply to this version."
            } else {
                &c.help
            };
            self.camp_help(help, &c.keys);
        }
    }

    fn stock_sort(&mut self, c: &Camp, row: usize) {
        const NAMES: [&str; 6] = ["Level", "Race", "HP", "MP", "Type", "Alphabetic"];
        let (x, y, w, step) = (390, 166, 500, 54);
        let bottom = y + step * NAMES.len() as i32;
        self.rect([0, 0, 1280, 720], INK, 166);
        self.rect([x - 4, y - 52, w + 8, bottom - y + 138], 0, 253);
        self.rect([x, y - 48, w, 48], 0xffa000, 255);
        self.iv_text([x, y - 41, w, 34], 0, "Sort", 0.5);
        self.silver_paper([x, y, w, bottom - y]);
        // Paint the raised row last, including its overlap and hit area.
        for i in (0..NAMES.len()).filter(|&i| i != row).chain([row]) {
            let active = i == row;
            let top = y + step * i as i32;
            let lift = (self.motion.lift(i) * 5.).round() as i32;
            let b = [x - 3 * lift, top - lift, w + 6 * lift, step + 2 * lift];
            if active {
                self.rect(b, 0, 255);
                self.rect([b[0], b[1] + b[3] - 4, b[2], 4], 0xc60000, 255);
            } else {
                self.rect([x, top + step - 2, w, 2], 0x404040, 148);
            }
            let h = if active { 38 } else { 30 };
            self.iv_text(
                [x, top + (step - h) / 2, w, h],
                if active { 0xffffff } else { 0 },
                NAMES[i],
                0.5,
            );
            if !c.keys.is_empty() {
                self.hits.push((b, Intent::Move(i)));
            }
        }
        self.art
            .sprite(&mut self.canvas, "common", 0, 0, [x, bottom + 6, w, 76], 1.);
        for (i, line) in c.help.lines().take(2).enumerate() {
            let y = bottom + 6 + help_line(76, c.help.contains('\n'), i);
            self.iv_text([x + 12, y, w - 24, 30], INK, line, 0.);
        }
        let live = self.hits.len();
        let keys = self.steady_keys(c.stock.phase == 3, &c.keys);
        self.actions_at(&keys, x + w, bottom + 89);
        if c.keys.is_empty() {
            self.hits.truncate(live);
        }
    }
    pub(super) fn inventory(&mut self, v: &crate::camp::Inventory) {
        self.heading("Item", v.macca, v.escort.as_ref());
        let count = v.list.len();
        // As on the lower screen the paper has all its lines, items or not.
        let rows = count.max(10) as i32;
        let step = 470 / rows;
        let top = 118;
        self.rect([42, 75, 1196, 37], 0, 255);
        self.glass([42, 112, 1196, 481]);
        self.rules([85, top, 1069], step, rows);
        self.iv_text([77, 78, 500, 30], 0xffa000, v.title, 0.);
        self.iv_number(
            [780, 82, 160, 24],
            PAPER,
            &format!("{}/{}", v.start + v.row + 1, v.total),
            1.,
        );
        self.iv_text([940, 78, 208, 30], PAPER, "On Hand", 1.);
        if v.total > count && count > 0 {
            // Page through the guest cursor without confirming the
            // consumable at the destination.
            self.scroll_track([1174, 126, 36, 454], v.start, count, v.total);
            if v.sort.is_none() && !v.keys.is_empty() {
                let cursor = v.start + v.row;
                if v.start > 0 {
                    self.hits.push((
                        [1164, 112, 74, 240],
                        Intent::Preview(cursor.saturating_sub(count)),
                    ));
                }
                if v.start + count < v.total {
                    self.hits.push((
                        [1164, 352, 74, 241],
                        Intent::Preview((cursor + count).min(v.total - 1)),
                    ));
                }
            }
        }
        for active in [false, true] {
            for (i, e) in v
                .list
                .iter()
                .enumerate()
                .filter(|(i, _)| (*i == v.row) == active)
            {
                let lift = if active { 9 } else { 0 };
                let x = if active { 57 } else { 92 };
                let y = top + i as i32 * step;
                let b = [x, y - lift, 1158 - x, step + 2 * lift];
                if active {
                    self.lit_bar(b);
                }
                // The red edge takes some of the bar's foot.
                let mid = y + step / 2 - if active { 4 } else { 0 };
                let icon = if active { 40 } else { 34 };
                if let Some(id) = e.icon {
                    self.tile(id, [x + if active { 11 } else { 8 }, mid, icon], active);
                }
                let color = match (v.dimmed & (1 << i) != 0, active) {
                    (true, true) => 0x9a9a9a,
                    (true, false) => 0x606060,
                    (_, true) => 0xffffff,
                    _ => 0,
                };
                let h = if active { 38 } else { 31 };
                let left = x + icon + if active { 19 } else { 14 };
                self.iv_text([left, mid - h / 2, 800, h], color, &e.name, 0.);
                if let Some(n) = e.detail.strip_prefix('×') {
                    let plate = [972, mid - 19, 142, 38];
                    self.number_plate(plate, active);
                    self.iv_name([982, mid - 12, 26, 26], 0xffffff, "x", 0.);
                    self.iv_number([1008, mid - 16, 95, 33], 0xffffff, n, 1.);
                } else if !e.detail.is_empty() {
                    self.iv_text([900, mid - 14, 214, 28], color, &e.detail, 1.);
                }
                if v.sort.is_none() && !v.keys.is_empty() {
                    self.hits.push((b, Intent::Move(v.start + i)));
                }
            }
        }
        self.all_keys = true;
        self.camp_help(&v.help, &v.keys);
        self.all_keys = false;
        if v.sort.is_some() {
            // The light would run on over the box.
            self.edge = None;
        }
        if let Some(index) = v.sort {
            let labels = [
                if v.title == "Expendables" {
                    "Item Type"
                } else {
                    "Type"
                },
                "On Hand",
                "Alphabetic",
            ];
            // The rows drop in one after another, and the bar comes last.
            let level = self.popups.menu.level(true, popup::Popups::SORT);
            let settled = level >= 2 * labels.len() as u32 + 6;
            let level = level as f32;
            let shown = |y: f32| popup::dropped(level, 231., 52., labels.len(), y);
            self.rect([0, 0, 1280, 592], INK, (157. * (level / 4.).min(1.)) as u8);
            self.popup([400, 185, 460, 207], 0., shown, |ui| {
                ui.rect([423, 185, 434, 207], INK, 255);
                ui.rect([427, 189, 426, 42], 0xffa800, 255);
                ui.text([427, 189, 426, 42], INK, 32., "Sort");
                for (i, label) in labels.iter().enumerate() {
                    ui.destination(
                        [427, 231 + i as i32 * 52, 426, 52],
                        label,
                        i,
                        settled && index == i,
                        settled && !v.keys.is_empty(),
                    );
                }
            });
        }
    }
    fn heading(&mut self, parent: &str, macca: u32, escort: Option<&crate::battle::Partner>) {
        self.balance(parent, "Macca", macca);
        if let Some(p) = escort {
            self.escort_strip(p, 548, 13);
        }
    }
    pub(super) fn balance(&mut self, parent: &str, label: &str, value: u32) {
        self.page(glass::PAGE);
        self.rect([0, 0, 1280, 57], 0, 238);
        self.align([40, 3, 220, 48], PAPER, 40., "Camp", 0.);
        if parent != "Camp" {
            self.align(
                [160, 5, 385, 44],
                0xffaf00,
                32.,
                &format!(" /  {}", parent),
                0.,
            );
        }
        self.rect([878, 7, 360, 42], 0xeeeeee, 213);
        self.rect([880, 9, 117, 38], 0x020507, 255);
        self.text([880, 8, 117, 40], GOLD, 29., label);
        self.iv_number([997, 10, 225, 36], 0, &value.to_string(), 1.);
    }
    pub(super) fn camp_help(&mut self, help: &str, keys: &[Action]) {
        let top = if matches!(self.previous, View::Camp(_)) {
            COMMAND_END
        } else {
            593 // Apps has its own list, with no command row.
        };
        let height = 672 - top;
        self.help_box([42, top, 1196, height]);
        for (i, line) in help.lines().take(2).enumerate() {
            let y = top + help_line(height, help.contains('\n'), i);
            self.iv_text([57, y, 1166, 30], 0x201e20, line, 0.);
        }
        self.actions_at(keys, 1238, 677);
    }
}

/// Where a line of help starts in its box, clear of the rules at both edges.
fn help_line(height: i32, two: bool, i: usize) -> i32 {
    if !two {
        return (height - 24) / 2;
    }
    let step = ((height - 12) / 2).min(32);
    (height - step - 26) / 2 + i as i32 * step
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::camp::Inventory;

    #[test]
    fn help_stays_between_the_rules_of_its_box() {
        // The same places as a facility's help, in a box of the same height.
        assert_eq!([0, 1].map(|i| help_line(76, true, i)), [9, 41]);
        assert_eq!(help_line(76, false, 0), 26);
        // Capitals start 2 below the line's top and tails end 26 below it.
        for height in [672 - COMMAND_END, 672 - 593] {
            assert!(help_line(height, true, 0) + 2 > 7);
            assert!(help_line(height, true, 1) + 26 <= height - 7);
        }
    }

    fn sample_ally() -> crate::pages::Hero {
        crate::pages::Hero {
            species: 1,
            smirk: false,
            ailments: 0,
            unit: 1,
            name: "Test".into(),
            hp: 40,
            max_hp: 100,
            mp: 12,
            max_mp: 24,
            level: 12,
        }
    }

    pub(crate) fn menu_fixture() -> Camp {
        Camp {
            alignment: None,
            relics_empty: false,
            members: vec![],
            escort: None,
            reserves: vec![],
            loadout: vec![],
            labels: ["Save", "Load", "App", "StreetPass", "Play Log"]
                .map(String::from)
                .to_vec(),
            parent: "Burroughs",
            help: "Save the game.".into(),
            row: 0,
            macca: 3869,
            keys: vec![],
            stock: crate::stock::Stock {
                materials: 0,
                capacity: 8,
                compact: false,
                party: [None; 3],
                order: vec![None; 8],
                selected: None,
                source: None,
                sort: None,
                recipients: None,
                dimmed: 0,
                phase: 1,
            },
        }
    }

    #[test]
    fn empty_relic_press_preserves_focus_and_expires_without_another_input() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut menu = menu_fixture();
        menu.parent = "Item";
        menu.labels = ["Expendable", "Relic", "Valuable"]
            .map(String::from)
            .to_vec();
        menu.row = 1;
        menu.relics_empty = true;
        let view = View::Camp(menu.clone());
        for frame in 1..=14 {
            let buttons = if frame == 2 { Pad::A } else { Pad::empty() };
            ui.inspect(frame, &view, false, buttons);
            ui.update(&view, frame, None);
            assert_eq!(ui.hints.relic_press > 0, (2..12).contains(&frame));
            assert_eq!(ui.hit((0.5, 560. / 720.), false), Some(Intent::Camp(1)));
        }
        ui.inspect(15, &view, false, Pad::A);
        menu.row = 2;
        ui.inspect(16, &View::Camp(menu.clone()), false, Pad::empty());
        assert_eq!(ui.hints.relic_press, 0);
        menu.row = 1;
        menu.relics_empty = false;
        ui.inspect(17, &View::Camp(menu), false, Pad::A);
        assert_eq!(ui.hints.relic_press, 0);
    }

    #[test]
    fn command_animation_leaves_the_last_stock_row_and_help_intact() {
        for aspect in [1.6, 16. / 9.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            let offset = (ui.panel.full.as_ref().map_or(720, |p| p.height()) - 720) / 2;
            let mut menu = menu_fixture();
            menu.help = "First line\nSecond line".into();
            for (n, compact) in [(8, false), (10, false), (10, true)] {
                menu.stock.capacity = n;
                menu.stock.order = (0..n).map(|i| (n == 10).then_some(i as u8)).collect();
                menu.stock.compact = compact;
                menu.reserves = vec![(n == 10).then(sample_ally); n];
                menu.row = 1;
                let view = View::Camp(menu.clone());
                ui.motion.advance(6, 0, 1);
                ui.update(&view, 1, None);
                for frame in 2..=8 {
                    ui.motion.advance(6, 1, frame);
                    ui.animation[0] = true;
                    ui.update(&view, frame, None);
                    assert_eq!(
                        ui.damage,
                        Some([[
                            0,
                            COMMAND_TOP as u32 + offset,
                            1280,
                            COMMAND_END as u32 + offset
                        ]])
                    );
                    let hit = |y: f32| ui.hit((318. / 1280., y / 720.), false);
                    assert_eq!(hit(490.), None);
                    assert_eq!(hit(520.), Some(Intent::Camp(0)));
                    assert_eq!(hit(610.), None);
                    let partial = ui.layer().clone();
                    ui.hints_changed = true;
                    ui.update(&view, frame, None);
                    assert!(ui.layer().data() == partial.data());
                }
            }
        }
    }

    #[test]
    fn the_chosen_command_moves_without_repainting_the_rest() {
        use crate::ui::cards::{beat, dip};
        for aspect in [1.6, 16. / 9.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            let offset = (ui.panel.full.as_ref().map_or(720, |p| p.height()) - 720) / 2;
            let mut menu = menu_fixture();
            menu.row = 1;
            let (left, step) = command_columns(menu.labels.len());
            let area = [left + step, COMMAND_TOP, left + 2 * step, COMMAND_END];
            let [l, t, r, b] = area.map(|v| v as u32);
            let view = View::Camp(menu.clone());
            let mut patches = 0;
            for frame in 1..200 {
                let before = ui.revision;
                ui.update(&view, frame, None);
                if frame > 1 && ui.revision != before {
                    patches += 1;
                    assert_eq!(ui.damage, Some([[l, t + offset, r, b + offset]]));
                }
                assert_eq!(ui.beat, (beat(frame), dip(frame)));
                let row = |h: &&(Box2, Intent)| matches!(h.1, Intent::Camp(_));
                assert_eq!(ui.hits.iter().filter(row).count(), menu.labels.len());
            }
            assert!(patches > 40, "{patches}");
            // It looks as if all of it had been painted.
            let partial = ui.layer().clone();
            ui.hints_changed = true;
            ui.update(&view, 199, None);
            assert!(ui.layer().data() == partial.data());
            // An empty bank does not call for attention.
            menu.parent = "Item";
            menu.labels = vec!["Expendable".into(), "Relic".into()];
            menu.relics_empty = true;
            let view = View::Camp(menu);
            ui.update(&view, 200, None);
            let before = ui.revision;
            (201..260).for_each(|frame| ui.update(&view, frame, None));
            assert_eq!(ui.revision, before);
        }
    }

    #[test]
    fn healing_and_revival_move_hits_with_the_roster() {
        let mut menu = menu_fixture();
        menu.labels.clear();
        menu.reserves = vec![None; 8];
        menu.stock.phase = 8;
        menu.stock.selected = Some(Cell::Party(2));
        menu.stock.recipients = Some(4);
        menu.keys = vec![Action(Pad::A, "OK")];
        let point = |x: f32, y: f32| (x / 1280., y / 720.);
        for aspect in [1.6, 16. / 9.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            for parent in ["Use skill", "Use item"] {
                menu.parent = parent;
                for compact in [false, true] {
                    menu.stock.compact = compact;
                    for active in [true, false] {
                        menu.keys = if active {
                            vec![Action(Pad::A, "OK")]
                        } else {
                            vec![]
                        };
                        let view = View::Camp(menu.clone());
                        assert!(sheet(&view));
                        ui.update(&view, 1, None);
                        assert_eq!(ui.layer().width(), 1280);
                        assert_eq!(
                            ui.hit(point(312., 267.), false),
                            active.then_some(Intent::Roster(Cell::Party(2)))
                        );
                        let row = if compact { 337. } else { 378. };
                        assert_eq!(
                            ui.hit(point(312., row), false),
                            active.then_some(Intent::Roster(Cell::Stock(2)))
                        );
                        assert_eq!(ui.hit(point(770., 145.), false), None);
                    }
                }
            }
        }
    }
    #[test]
    fn media_confirms_once_on_each_eligible_card_and_retires_during_the_effect() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut menu = menu_fixture();
        menu.parent = "Use skill";
        menu.labels.clear();
        menu.keys = vec![Action(Pad::A, "OK")];
        let unit = sample_ally();
        menu.members = vec![(0, unit.clone()), (2, unit.clone())];
        menu.reserves = vec![None; 8];
        menu.reserves[1] = Some(unit);
        menu.stock.order[1] = Some(0);
        for compact in [false, true] {
            menu.stock.compact = compact;
            for (phase, mask) in [(10, 0x24), (20, 0x24), (10, 0)] {
                menu.stock.phase = phase;
                menu.stock.recipients = Some(mask);
                menu.stock.dimmed = !mask;
                let view = View::Camp(menu.clone());
                ui.update(&view, 1, None);
                let hit = |x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
                let cast = (phase == 10 && mask != 0).then_some(Intent::Key(Pad::A));
                assert_eq!(hit(310., 270.), cast);
                assert_eq!(hit(198., if compact { 340. } else { 381. }), cast);
                assert_eq!(hit(70., 270.), None);
                assert_eq!(hit(198., 270.), None);
            }
        }
    }
    #[test]
    fn group_outline_does_not_turn_healthy_ko_or_deployed_rows_into_targets() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut menu = menu_fixture();
        menu.parent = "Use item";
        menu.labels.clear();
        menu.keys = vec![Action(Pad::A, "OK")];
        let unit = crate::pages::Hero {
            species: 1,
            smirk: false,
            ailments: 0,
            unit: 1,
            name: "Test".into(),
            hp: 100,
            max_hp: 100,
            mp: 12,
            max_mp: 24,
            level: 12,
        };
        menu.members = vec![
            (0, unit.clone()),
            (1, unit.clone()),
            (
                3,
                crate::pages::Hero {
                    hp: 0,
                    ..unit.clone()
                },
            ),
        ];
        menu.reserves = vec![None; 8];
        menu.reserves[0] = Some(unit);
        menu.stock.order[0] = Some(0);
        menu.stock.party[0] = Some(0);
        menu.stock.phase = 10;
        menu.stock.recipients = Some(0);
        menu.stock.dimmed = u32::MAX;
        for compact in [false, true] {
            menu.stock.compact = compact;
            ui.update(&View::Camp(menu.clone()), 1, None);
            let has_rim = |x, y| {
                let p = ui.canvas.pixel(x, y).unwrap();
                [p.red(), p.green(), p.blue()] == [0xa2, 0xe1, 0x49]
            };
            assert!(has_rim(8, 250));
            assert!(has_rim(136, 250));
            assert!(!has_rim(264, 250));
            assert!(has_rim(392, 250));
            assert!(!has_rim(8, if compact { 329 } else { 365 }));
            assert_eq!(ui.hit((73. / 1280., 270. / 720.), false), None);
            assert_eq!(ui.hit((448. / 1280., 270. / 720.), false), None);
        }
        menu.stock.recipients = Some(1 << 4);
        assert!(!menu.stock.group_target(Cell::Stock(0)));
    }

    #[test]
    fn stock_sort_captures_only_the_raised_rows_until_dismissed() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut menu = menu_fixture();
        menu.stock.phase = 15;
        menu.keys = vec![Action(Pad::A, "OK")];
        for row in [0, 1, 5] {
            menu.stock.sort = Some(row);
            ui.motion.advance(617, row, 1);
            ui.update(&View::Camp(menu.clone()), 1, None);
            let hit = |x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
            for i in 0..6 {
                assert_eq!(hit(660., 190. + 54. * i as f32), Some(Intent::Move(i)));
            }
            assert_eq!(hit(315., 545.), None);
            assert_eq!(hit(570., 515.), None);
            if row == 0 {
                assert_eq!(hit(378., 223.), Some(Intent::Move(row)));
            }
        }
        menu.keys.clear();
        ui.update(&View::Camp(menu.clone()), 1, None);
        assert_eq!(ui.hit((660. / 1280., 195. / 720.), false), None);
    }

    #[test]
    fn burroughs_releases_both_commands_during_file_transitions() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut menu = menu_fixture();
        for (frame, phase) in [(1, 1), (2, 0), (3, 1)] {
            menu.stock.phase = phase;
            menu.keys = if phase == 0 {
                vec![]
            } else {
                vec![Action(Pad::A, "OK")]
            };
            ui.update(&View::Camp(menu.clone()), frame, None);
            for (i, x) in [318., 479.].into_iter().enumerate() {
                assert_eq!(
                    ui.hit((x / 1280., 534. / 720.), false),
                    (phase != 0).then_some(Intent::Camp(i))
                );
            }
        }
    }

    fn inventory_fixture() -> Inventory {
        Inventory {
            escort: None,
            title: "Key Items",
            list: vec![crate::battle::Entry {
                id: None,
                rank: 0,
                name: "Gauntlet".into(),
                detail: "×1".into(),
                icon: None,
            }],
            total: 1,
            start: 0,
            row: 0,
            dimmed: 0,
            sort: None,
            keys: vec![Action(Pad::X, "Sort")],
            help: String::new(),
            macca: 0,
        }
    }

    #[test]
    fn inventory_rail_turns_a_page_without_using_the_highlighted_item() {
        use crate::controls::Controls;
        use zakuro_core::services::hid::InputState;
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut items = inventory_fixture();
        items.total = 23;
        items.list.resize(11, items.list[0].clone());
        items
            .keys
            .extend([Action(Pad::A, "OK"), Action(Pad::B, "Back")]);
        let mut controls = Controls::default();
        let mut down = None;
        for (tick, start, row, sort, up_to, down_to) in [
            (1, 0, 0, None, None, Some(11)),
            (2, 1, 10, None, Some(0), Some(22)),
            (3, 12, 10, None, Some(11), None),
            (4, 12, 10, Some(0), None, None),
        ] {
            items.start = start;
            items.row = row;
            items.sort = sort;
            let view = View::Inventory(items.clone());
            ui.inspect(tick, &view, tick == 2, Pad::empty());
            ui.update(&view, tick, None);
            let hit = |y: f32| ui.hit((1200. / 1280., y / 720.), false);
            assert_eq!(hit(130.), up_to.map(Intent::Preview));
            assert_eq!(hit(565.), down_to.map(Intent::Preview));
            // Back and OK are among the keys, not a hint to hold for.
            assert!(ui.hint_hits.is_empty());
            for key in [Pad::A, Pad::B] {
                assert!(ui.hits.iter().any(|h| h.1 == Intent::Key(key)));
            }
            if tick == 1 {
                down = hit(565.);
                let mut input = InputState::default();
                controls.apply(&view, &mut input, down);
                assert_eq!(input.buttons, Pad::DOWN);
            } else if tick == 2 {
                for _ in 0..16 {
                    let mut input = InputState::default();
                    controls.apply(&view, &mut input, None);
                    assert!(!input.buttons.contains(Pad::A));
                }
                assert_eq!(
                    ui.hit((1121. / 1280., 581. / 720.), false),
                    Some(Intent::Move(11))
                );
            } else if tick == 4 {
                let mut input = InputState::default();
                controls.apply(&view, &mut input, down);
                assert!(input.buttons.is_empty());
            }
        }
    }

    #[test]
    fn the_inventory_sort_unfolds_from_the_top_before_its_bar_comes() {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        let mut items = inventory_fixture();
        items.sort = Some(0);
        // Beside the words of each row.
        let tone = |ui: &Ui, row: u32| ui.canvas.pixel(800, 250 + row * 52).unwrap().red();
        let mut run = |items: &Inventory, tick| {
            let view = View::Inventory(items.clone());
            ui.animation[0] |= ui.popups.sample(&view, tick);
            ui.update(&view, tick, None);
            let hit = ui.hit((0.5, 257. / 720.), false);
            ([0, 1, 2].map(|row| tone(&ui, row)), hit)
        };
        let begun = run(&items, 10).0;
        let mut last = begun;
        for tick in 11..22 {
            let (now, hit) = run(&items, tick);
            assert_eq!(hit, None);
            assert!(now[0] >= now[1] && now[1] >= now[2] || tick < 14);
            last = now;
        }
        assert!(last.iter().all(|v| *v > 150), "{last:?}");
        let (now, hit) = run(&items, 22);
        assert!(now[0] < 20 && now[1..] == last[1..]);
        assert_eq!(hit, Some(Intent::Move(0)));
        // It goes at once, and starts over the next time.
        items.sort = None;
        run(&items, 30);
        items.sort = Some(0);
        assert_eq!(run(&items, 31).0, begun);
    }

    #[test]
    fn inventory_sort_releases_the_list_before_accepting_sort_clicks() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut items = inventory_fixture();
        for (tick, sort, enabled) in [
            (1, None, true),
            (2, None, false),
            (3, Some(0), false),
            (4, Some(0), true),
        ] {
            items.sort = sort;
            items.keys = if enabled {
                vec![Action(Pad::A, "OK")]
            } else {
                vec![]
            };
            ui.update(&View::Inventory(items.clone()), tick, None);
            let at = |y: f32| ui.hit((0.5, y / 720.), false);
            assert_eq!(
                at(110.),
                (enabled && sort.is_none()).then_some(Intent::Move(0))
            );
            assert_eq!(
                at(324.),
                (enabled && sort.is_some()).then_some(Intent::Move(1))
            );
        }
    }
}
