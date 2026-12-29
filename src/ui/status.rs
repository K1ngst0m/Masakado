use super::*;
use crate::{
    pages::Hero,
    status::{Content, Status},
    stock::{Cell, Stock},
};

// Status sprite 26/1000 runs continuously while browsing History, including
// cursor moves. Its additive light is visible three display ticks later.
pub(super) fn history_intensity(view: &View, m: &zakuro_core::memory::Memory) -> Option<f32> {
    let View::Status(Status {
        content:
            Content::History {
                entries,
                sort: None,
                ..
            },
        ..
    }) = view
    else {
        return None;
    };
    if entries.is_empty() {
        return None;
    }
    let h = crate::game::ptr(m, 0x44e190)?;
    if m.plain_read32(h + 0x140)? != 26 || m.plain_read32(h + 0x144)? != 1000 {
        return None;
    }
    Some(f32::from_bits(m.plain_read32(h + 0x160)?))
}

fn history_rect(i: usize, first: usize) -> Box2 {
    [
        3 + (i % 4) as i32 * 122,
        250 + ((i - first) / 4) as i32 * 40,
        120,
        38,
    ]
}

impl Ui {
    fn history_cell(&mut self, b @ [x, y, ..]: Box2, id: u16, times: u16, on: bool) {
        self.rect(
            b,
            if on { 0x73e329 } else { 0xdddddd },
            if on { 255 } else { 226 },
        );
        self.art
            .eye(&mut self.canvas, id, [x + 3, y + 3, 64, 32], 1.);
        if on {
            let light = self.history_flash.intensity;
            let mut paint = Paint {
                blend_mode: tiny_skia::BlendMode::Plus,
                ..Paint::default()
            };
            paint.set_color_rgba8(123, 240, 41, light);
            let [x, y, w, h] = place(b, self.canvas.zoom).map(|v| v as f32);
            self.canvas.fill_rect(
                Rect::from_xywh(x, y, w, h).unwrap(),
                &paint,
                Transform::identity(),
                None,
            );
        }
        self.iv_number([x + 69, y + 8, 48, 22], 0, &format!("×{times}"), 1.);
    }

    // The selected cell is opaque. Repaint only that cell while the rest
    // of the page and all of its hit regions stay unchanged.
    pub(super) fn refresh_history_focus(&mut self, v: &Status) -> bool {
        let Content::History {
            entries,
            selected,
            first,
            sort: None,
        } = &v.content
        else {
            return false;
        };
        let Some(&(id, times)) = entries.get(*selected) else {
            return false;
        };
        let b @ [x, y, w, h] = history_rect(*selected, *first);
        self.clear_patch([x, y, x + w, y + h].map(|n| n as u32));
        self.history_cell(b, id, times, true);
        true
    }

    pub(super) fn roster_exit(&mut self, sheet: &Status, age: u8) {
        let offset = if sheet.summoning() {
            // Fusion Lite's top sheet translates 120 of 240 guest pixels
            // per tick. Do not leave a floating list over the enemy.
            usize::from(age / 2) * self.viewport[1] as usize / 2
        } else {
            // Swap and revive hold for five display ticks, then one column
            // slides away per pair of ticks.
            usize::from(age.saturating_sub(3) / 2) * 130
        };
        if offset >= 520 {
            return;
        }
        self.status(sheet);
        self.lay_page();
        self.drop_openings();
        self.foot = self.foot.map(|wide| wide - offset as i32);
        self.edge = None;
        self.hits.clear();
        if offset != 0 {
            let zoom = self.canvas.zoom;
            let pixels = |v: usize| (v as f32 * zoom).round() as usize;
            let (shift, wide) = (pixels(offset) * 4, pixels(530) * 4);
            let (stride, above) = (self.canvas.width() as usize * 4, pixels(216));
            // Include the cursor glow past the outermost card.
            for row in self.canvas.data_mut().chunks_exact_mut(stride).skip(above) {
                let panel = &mut row[..wide];
                panel.copy_within(shift.., 0);
                panel[wide - shift..].fill(0);
            }
        }
    }

    pub(super) fn status(&mut self, v: &Status) {
        if self.turn_tabs(v) {
            return;
        }
        self.status_body(v);
        self.status_footer(v);
    }

    pub(super) fn status_body(&mut self, v: &Status) {
        match &v.content {
            Content::Enemies(grid) => {
                self.rect([0, 216, 520, 504], 0, 255);
                self.iv_name([0, 220, 520, 22], LIME, "Analyze", 0.5);
                self.silver_paper([0, 247, 520, 365]);
                let n = grid.cells() as i32;
                let step = (500 / n.max(1)).min(100);
                for i in 0..n {
                    let Some(slot) = grid.draw(&self.art, &mut self.eye, i as usize, [85, 168, 29])
                    else {
                        continue;
                    };
                    let x = 260 - step * n / 2 + i * step;
                    let w = step - 10;
                    let y = 428 - w / 4;
                    let b = [x, y - 3, w + 6, w / 2 + 6];
                    self.rect(b, if v.row == slot { 0x78cb0e } else { 0x363438 }, 255);
                    crate::iv_art::blit(&mut self.canvas, &self.eye, [x + 3, y, w, w / 2], 1.);
                    self.hits.push((b, Intent::Enemy(slot)));
                }
            }
            Content::Dismiss { unit, answers } => {
                // End the card at the top edge of the guest dialogue. Keep
                // its question and the portrait visible through both phases.
                let h = self.viewport[1];
                let bottom = (720 - h) / 2 + (181 * h + 120) / 240;
                self.rect([0, 216, 520, bottom - 216], 0, 255);
                self.art.sprite(
                    &mut self.canvas,
                    "commonbg",
                    0,
                    0,
                    [0, 216, 520, bottom - 216],
                    1.,
                );
                self.rect([0, 216, 520, 70], 0, 232);
                self.unit_eye(unit, [15, 228, 92, 46]);
                self.iv_name([120, 236, 291, 30], 0xffae00, &unit.name, 0.);
                self.iv_name(
                    [415, 238, 91, 26],
                    0xffffff,
                    &format!("Lv.{}", unit.level),
                    1.,
                );
                if !answers.is_empty() {
                    let y = 370 - answers.len() as i32 * 25;
                    self.silver_paper([0, y - 8, 520, answers.len() as i32 * 50 + 16]);
                    for (i, label) in answers.iter().enumerate() {
                        let row = [5, y + 50 * i as i32, 510, 50];
                        if v.row == i {
                            self.rect(row, 0, 255);
                            self.iv_text([24, row[1] + 9, 30, 32], LIME, ">", 0.);
                        }
                        self.iv_text(
                            [63, row[1] + 9, 434, 32],
                            if v.row == i { LIME } else { 0 },
                            label,
                            0.,
                        );
                        self.hits.push((row, Intent::Choice(i)));
                    }
                }
            }
            Content::Roster { slots, grid } => {
                self.sheet_roster(slots.iter().map(Option::as_ref), grid);
            }
            Content::Skills { entries, .. } | Content::Equipment(entries) => {
                let (title, slots, future) = match &v.content {
                    Content::Skills { future, .. } => ("SKILLS", 8, future.as_deref()),
                    _ => ("EQUIPMENT", 7, None),
                };
                self.sheet_label(match v.tag {
                    "lite_result" => "Result",
                    "lite_parent_1" => "1st",
                    "lite_parent_2" => "2nd",
                    _ => title,
                });
                self.tab_arrows(&v.keys);
                let step = if let Some(icons) = future {
                    self.learnable(icons);
                    36
                } else {
                    45
                };
                // An empty row has a rule on IV's paper, but no cursor or
                // click target. Analyze may reveal just one move.
                self.rules([12, 249, 496], step, slots as i32);
                for on in [false, true] {
                    for (i, e) in entries.iter().enumerate().take(slots) {
                        if (i == v.row) != on {
                            continue;
                        }
                        let lift = if on { 4 } else { 0 };
                        let x = if on { 7 } else { 12 };
                        let y = 249 + i as i32 * step;
                        let b = [x, y - lift, 510 - x, step + 2 * lift];
                        if on {
                            self.lit_bar(b);
                        }
                        let inherited = matches!(&v.content, Content::Skills { inherited, .. } if *inherited & (1 << i) != 0);
                        let color = match (inherited, on) {
                            (true, true) => LIME,
                            (true, false) => 0x177711,
                            (_, true) => 0xffffff,
                            _ => 0,
                        };
                        self.sheet_row(e, b, on, color);
                        self.hits.push((b, Intent::Move(i)));
                    }
                }
            }
            Content::History {
                entries,
                selected,
                first,
                sort,
            } => {
                self.page(glass::SHEET);
                self.rect([0, 216, 520, 31], 0, 255);
                self.art
                    .sprite(&mut self.canvas, "status", 1, 184, [164, 222, 192, 18], 1.);
                if sort.is_none() {
                    self.tab_arrows(&v.keys);
                }
                self.scroll_track(
                    [493, 254, 24, 350],
                    first / 4,
                    9,
                    entries.len().div_ceil(4).max(1),
                );
                if entries.is_empty() {
                    self.rect([59, 402, 402, 41], 0xffffff, 255);
                    self.rect([61, 404, 398, 37], 0, 255);
                    self.iv_name(
                        [65, 411, 390, 22],
                        0xffffff,
                        "It has not been fused before.",
                        0.5,
                    );
                }
                for (i, &(id, times)) in entries.iter().enumerate().skip(*first).take(36) {
                    let b = history_rect(i, *first);
                    self.history_cell(b, id, times, i == *selected);
                    if sort.is_none() {
                        self.hits.push((b, Intent::History(i)));
                    }
                }
                if let Some(row) = sort {
                    self.sheet_sort(&["Race", "Summons", "Level", "Alphabetic"], *row);
                }
            }
            Content::Profile {
                lines,
                total,
                alignment,
            } => {
                self.profile_sheet(lines, *total, v.row, alignment, &v.keys);
                if v.name == "???" {
                    self.iv_text([0, 375, 520, 128], 0x77767a, "?", 0.5);
                }
            }
        }
    }

    fn status_footer(&mut self, v: &Status) {
        if matches!(&v.content,Content::Roster{grid,..} if grid.materials.count_ones()==2) {
            if v.tag == "lite_place" {
                self.actions_at(&v.keys, 518, 216);
            }
        } else if matches!(v.content, Content::Dismiss { .. }) {
            self.actions_at(&v.keys, 515, 438);
        } else if matches!(v.content, Content::Profile { .. }) {
            self.footer_keys(520, &v.keys);
        } else if let Content::Roster { grid, .. } = &v.content {
            let live = self.hits.len();
            let keys = self.steady_keys(grid.phase == 3, &v.keys);
            self.roster_footer(&v.help, &keys);
            if v.keys.is_empty() {
                self.hits.truncate(live);
            }
        } else {
            self.sheet_footer(&v.help, &v.keys);
        }
        if v.tag == "status_transition"
            || (v.keys.is_empty()
                && matches!(&v.content, Content::Roster { grid, .. } if grid.sort.is_some()))
        {
            self.hits.clear();
        }
    }
}

impl Ui {
    pub(super) fn sheet_roster<'a>(
        &mut self,
        slots: impl Iterator<Item = Option<&'a Hero>>,
        grid: &Stock,
    ) {
        // Keep the guest's ability sheet, resistances and full portrait.
        // The roster only occupies the area below its vitals.
        let place = grid.materials.count_ones() == 2;
        let party_h = if grid.compact {
            44
        } else if place {
            60
        } else {
            80
        };
        let party_top = if place { 258 } else { 250 };
        let bar = party_top + party_h + if place { 0 } else { 4 };
        let top = bar + if place { 29 } else { 31 };
        // The backdrop shows between the cards, as on the lower screen.
        let gap = if place || grid.compact { 3 } else { 4 };
        let bands = super::roster::stock_bands(
            &grid.order,
            if place { 473 - top } else { 609 - top },
            if grid.compact { 45 } else { 84 },
        );
        let end = if place { 474 } else { 720 };
        self.page([0, 216, 520, end - 216]);
        self.sheet_band([216, party_top - 220], "Party", None);
        let n = grid.order.iter().flatten().count();
        self.sheet_band([bar, 27], "Stock", Some((n, usize::from(grid.capacity))));
        let mut cursor = None;
        for (i, slot) in slots.enumerate() {
            let (y, h, cell) = if i < 4 {
                (party_top, party_h, Cell::Party(i))
            } else {
                let (y, step) = bands[i / 4 - 1];
                (top + y, step - gap, Cell::Stock(i - 4))
            };
            let x = 6 + 128 * (i as i32 % 4);
            let area = [x, y, 124, h];
            self.roster_card(grid, cell, area, slot, false);
            if grid.materials & (1 << i) != 0 {
                let h = area[3].min(24);
                let mark = [x + 57, y + area[3] - h, 68, h];
                self.rect(mark, 0, 224);
                self.iv_name(mark, 0xd0ff55, if place { "Fuse" } else { "1st" }, 0.5);
            }
            if slot.is_some() && grid.group_target(cell) {
                if grid.phase == 20 {
                    self.rect(area, 0x36e7ff, 108);
                } else {
                    // One confirm heals the whole group. Never navigate to
                    // the clicked card or reuse a stale single-target cursor.
                    self.hits.push((area, Intent::Key(Pad::A)));
                }
                self.roster_cursor(area);
            }
            if crate::controls::focusable(grid, cell) {
                self.hits.push((area, Intent::Roster(cell)));
            }
            if grid.selected == Some(cell) {
                cursor = Some(area);
            }
        }
        // The green glow extends beyond the card. Draw it after its neighbours.
        if let Some(area) = cursor {
            if grid.phase == 19 {
                self.rect(area, 0x36e7ff, 108);
            }
            self.roster_cursor(area);
        }
        if let Some(row) = grid.sort {
            self.sheet_sort(&["Level", "Race", "HP", "MP", "Type", "Alphabetic"], row);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Controls;
    use zakuro_core::services::hid::InputState;

    #[test]
    fn analyze_only_exposes_the_current_skill_and_live_tabs() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut v = Status {
            turn: None,
            tag: "enemy_skills",
            name: "Ippon-Datara".into(),
            keys: vec![Action(Pad::L, "All"), Action(Pad::R, "Profile")],
            row: 0,
            help: Default::default(),
            content: Content::Skills {
                inherited: 0,
                future: None,
                entries: vec![crate::battle::Entry {
                    name: "Fang Breaker".into(),
                    id: Some(169),
                    icon: Some(7),
                    rank: 0,
                    detail: "12 MP".into(),
                }],
            },
        };
        let point = |x: f32, y: f32| (x / 1280., y / 720.);
        ui.update(&View::Status(v.clone()), 1, None);
        assert_eq!(ui.hit(point(90., 270.), false), Some(Intent::Move(0)));
        assert!(ui.hit(point(90., 320.), false).is_none());
        assert_eq!(ui.hit(point(500., 230.), false), Some(Intent::Key(Pad::R)));
        v.tag = "status_transition";
        ui.update(&View::Status(v), 2, None);
        assert!(ui.hits.is_empty());
    }

    fn swap(phase: u32, selected: Cell, compact: bool) -> View {
        let grid = Stock {
            materials: 0,
            compact,
            capacity: 24,
            party: [Some(1), None, Some(0)],
            order: (0..24).map(|i| (i < 4).then_some(i)).collect(),
            selected: Some(selected),
            source: match phase {
                4 => Some(Cell::Stock(2)),
                6 => Some(Cell::Party(2)),
                _ => None,
            },
            dimmed: !((1 << 2) | (1 << 6)),
            recipients: Some((1 << 2) | (1 << 6)),
            sort: None,
            phase,
        };
        View::Status(Status {
            turn: None,
            tag: "battle_swap",
            name: String::new(),
            keys: vec![Action(Pad::A, "OK")],
            row: selected.index(),
            help: Default::default(),
            content: Content::Roster {
                slots: vec![None; 28],
                grid,
            },
        })
    }

    #[test]
    fn fusion_placement_leaves_room_for_the_guest_and_retires_hits_on_commit() {
        for compact in [true, false] {
            let mut ui = Ui::new(None, 1.6).unwrap();
            let View::Status(mut s) = swap(8, Cell::Party(2), compact) else {
                unreachable!()
            };
            s.tag = "lite_place";
            s.keys = vec![Action(Pad::Y, "Zoom out")];
            let Content::Roster { grid, .. } = &mut s.content else {
                unreachable!()
            };
            grid.materials = 6;
            ui.update(&View::Status(s.clone()), 1, None);
            assert_eq!(
                ui.hit((300. / 1280., 280. / 720.), false),
                Some(Intent::Roster(Cell::Party(2)))
            );
            assert!(ui.canvas.data()[489 * 1280 * 4..].iter().all(|&b| b == 0));
            s.tag = "status_transition";
            s.keys.clear();
            ui.update(&View::Status(s), 2, None);
            assert!(ui.hits.is_empty() && ui.hint_hits.is_empty());
        }
    }

    #[test]
    fn committed_placement_tracks_the_sheet_and_drops_all_hits() {
        for (aspect, dx) in [(1.6, 400), (16. / 9., 360)] {
            let mut ui = Ui::new(None, aspect).unwrap();
            let View::Status(mut sheet) = swap(14, Cell::Party(1), false) else {
                unreachable!()
            };
            sheet.tag = "status_transition";
            sheet.keys.clear();
            let Content::Roster { grid, .. } = &mut sheet.content else {
                unreachable!()
            };
            grid.materials = 6;
            let exit = |age| View::RosterExit {
                sheet: sheet.clone(),
                age,
            };
            ui.update(&exit(0), 1, None);
            let original = ui.canvas.data().to_vec();
            assert!(original.iter().any(|&v| v != 0));
            ui.update(&exit(2), 2, None);
            assert!(ui.hits.is_empty() && ui.hint_hits.is_empty());
            for (before, after) in original
                .chunks_exact(1280 * 4)
                .zip(ui.canvas.data().chunks_exact(1280 * 4))
            {
                assert_eq!(&before[dx * 4..], &after[..(1280 - dx) * 4]);
                assert!(after[(1280 - dx) * 4..].iter().all(|&v| v == 0));
            }
            for age in [4, 6, 8, 10] {
                ui.update(&exit(age), u64::from(age) + 1, None);
                assert!(ui.canvas.data().iter().all(|&v| v == 0));
                assert!(ui.hits.is_empty() && ui.hint_hits.is_empty());
            }
        }
    }

    #[test]
    fn closing_roster_keeps_the_art_but_drops_clicks_and_queued_navigation() {
        for tag in ["battle_revive", "battle_swap"] {
            let mut ui = Ui::new(None, 1.6).unwrap();
            let mut input = InputState::default();
            let mut controls = Controls::default();
            let mut v = swap(8, Cell::Stock(0), tag == "battle_revive");
            let View::Status(s) = &mut v else {
                unreachable!()
            };
            s.tag = tag;
            s.keys.push(Action(Pad::R, "Skill"));
            ui.inspect(1, &v, true, Pad::empty());
            ui.update(&v, 1, None);
            assert!(!ui.hits.is_empty());
            assert!(!ui.hint_hits.is_empty());
            let strip = |ui: &Ui| ui.canvas.data()[216 * 1280 * 4..672 * 1280 * 4].to_vec();
            let old = strip(&ui);
            controls.apply(&v, &mut input, Some(Intent::Roster(Cell::Stock(2))));
            assert_eq!(input.buttons, Pad::RIGHT);
            for tick in 0..11 {
                v.close_roster();
                ui.update(&v, 2 + tick, None);
                assert!(ui.hits.is_empty() && ui.hint_hits.is_empty());
                for stale in [
                    None,
                    Some(Intent::Key(Pad::R)),
                    Some(Intent::Roster(Cell::Stock(0))),
                ] {
                    input.buttons = Pad::empty();
                    controls.apply(&v, &mut input, stale);
                    assert!(input.buttons.is_empty());
                }
                let x = match tick {
                    0..=4 => 0,
                    5..=6 => 130,
                    7..=8 => 260,
                    _ => 390,
                };
                for (out, before) in strip(&ui)
                    .chunks_exact(1280 * 4)
                    .zip(old.chunks_exact(1280 * 4))
                {
                    assert_eq!(&out[..(1280 - x) * 4], &before[x * 4..]);
                    assert!(out[(1280 - x) * 4..].iter().all(|byte| *byte == 0));
                }
            }
            input.buttons = Pad::B;
            controls.apply(&v, &mut input, None);
            assert_eq!(input.buttons, Pad::B);
        }
    }

    #[test]
    fn revival_click_only_confirms_the_eligible_slot() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        for (n, cell) in [Cell::Party(2), Cell::Stock(1), Cell::Stock(0)]
            .into_iter()
            .enumerate()
        {
            let mut view = swap(8, cell, false);
            let View::Status(s) = &mut view else {
                unreachable!()
            };
            s.tag = "battle_revive";
            let Content::Roster { grid, .. } = &mut s.content else {
                unreachable!()
            };
            grid.recipients = Some(1 << 4);
            grid.dimmed = !(1 << 4);
            ui.update(&view, n as u64 + 1, None);
            let (x, y) = match cell {
                Cell::Party(i) => (i * 129 + 50, 270),
                Cell::Stock(i) => (i * 129 + 50, 372),
            };
            let click = ui.hit((x as f32 / 1280., y as f32 / 720.), false);
            assert_eq!(click, Some(Intent::Roster(cell)));
            let mut input = InputState::default();
            Controls::default().apply(&view, &mut input, click);
            assert_eq!(
                input.buttons,
                if cell == Cell::Stock(0) {
                    Pad::A
                } else {
                    Pad::empty()
                }
            );
        }
    }

    #[test]
    fn status_sort_cannot_accept_a_row_until_the_strip_is_live() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut controls = Controls::default();
        let mut view = swap(15, Cell::Party(2), false);
        for live in [false, true] {
            let View::Status(s) = &mut view else {
                unreachable!()
            };
            s.tag = "status_sort";
            let Content::Roster { grid, .. } = &mut s.content else {
                unreachable!()
            };
            grid.sort = Some(2);
            s.keys = if live {
                vec![Action(Pad::A, "OK")]
            } else {
                vec![]
            };
            ui.update(&view, u64::from(live) + 1, None);
            assert_eq!(
                ui.hit((269. / 1280., 403. / 720.), false),
                live.then_some(Intent::Move(2))
            );
            let mut input = InputState::default();
            controls.apply(&view, &mut input, Some(Intent::Move(2)));
            assert_eq!(input.buttons, if live { Pad::A } else { Pad::empty() });
        }
    }

    #[test]
    fn cross_page_click_waits_for_the_guest_and_yields_to_manual_input() {
        for cancel in [false, true] {
            let mut c = Controls::default();
            let mut input = InputState::default();
            let destination = Intent::Roster(Cell::Stock(14));
            c.apply(
                &swap(8, Cell::Stock(3), false),
                &mut input,
                Some(destination),
            );
            assert_eq!(input.buttons, Pad::RIGHT);
            for i in 0..22 {
                let manual = if i == 10 && cancel {
                    Pad::B
                } else {
                    Pad::empty()
                };
                input.buttons = manual;
                c.apply(&swap(3, Cell::Stock(3), false), &mut input, None);
                assert_eq!(input.buttons, manual);
            }
            c.apply(&swap(8, Cell::Stock(15), false), &mut input, None);
            assert_eq!(input.buttons, if cancel { Pad::empty() } else { Pad::LEFT });
        }
    }
    #[test]
    fn compact_stock_keeps_one_continuous_grid() {
        for (source, to, compact, expected) in [
            (0, 15, false, Pad::LEFT),
            (3, 15, false, Pad::RIGHT),
            (23, 0, false, Pad::UP),
            (15, 0, false, Pad::RIGHT),
            (3, 15, true, Pad::DOWN),
            (15, 3, true, Pad::UP),
        ] {
            let mut input = InputState::default();
            Controls::default().apply(
                &swap(8, Cell::Stock(source), compact),
                &mut input,
                Some(Intent::Roster(Cell::Stock(to))),
            );
            assert_eq!(input.buttons, expected);
        }
    }

    #[test]
    fn exchange_clicks_follow_the_active_section_after_zoom() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        for (tick, phase, small) in [(0, 8, false), (1, 6, false), (2, 6, true), (3, 4, true)] {
            let selected = if phase == 4 {
                Cell::Party(2)
            } else {
                Cell::Stock(1)
            };
            ui.update(&swap(phase, selected, small), tick, None);
            let at = |x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
            let party = at(311., 269.);
            let stock = at(332., 385.);
            assert_eq!(
                party,
                (phase != 6).then_some(Intent::Roster(Cell::Party(2)))
            );
            assert_eq!(
                stock,
                (phase != 4).then_some(Intent::Roster(Cell::Stock(if small { 6 } else { 2 })))
            );
            assert_eq!(
                at(468., if small { 570. } else { 590. }),
                (phase != 4).then_some(Intent::Roster(Cell::Stock(23)))
            );
            assert_eq!(at(377., 630.), None);
        }
    }

    #[test]
    fn empty_party_target_and_sorted_source_survive_zoom_together() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        for (tick, compact) in [false, true, false].into_iter().enumerate() {
            let mut view = swap(4, Cell::Party(2), compact);
            let View::Status(s) = &mut view else {
                unreachable!()
            };
            s.tag = "summon";
            let Content::Roster { slots, grid } = &mut s.content else {
                unreachable!()
            };
            slots[6] = Some(Hero {
                species: 292,
                level: 18,
                name: "Nozuchi".into(),
                hp: 265,
                max_hp: 265,
                mp: 52,
                max_mp: 52,
                ailments: 0,
                smirk: false,
                unit: 3,
            });
            grid.recipients = Some(1 << 2);
            ui.update(&view, tick as u64, None);
            let sy = if compact { 329 } else { 365 };
            let pixel = |x, y| ui.canvas.pixel(x, y).unwrap();
            let green = pixel(272, 254);
            let yellow = pixel(265, sy);
            assert!(green.green() > green.red() && green.red() > green.blue());
            assert!(yellow.red() > 240 && yellow.green() > 240 && yellow.blue() < 180);
            assert_eq!(
                ui.hit((310. / 1280., 270. / 720.), false),
                Some(Intent::Roster(Cell::Party(2)))
            );
            assert_eq!(ui.hit((310. / 1280., (sy + 14) as f32 / 720.), false), None);
        }
    }

    #[test]
    fn the_sheet_goes_on_to_the_end_of_the_screen_and_leaves_with_it() {
        let sheet = swap(8, Cell::Stock(0), false);
        let below = |ui: &Ui, height: u32| {
            let shot = ui.capture(
                &(vec![0; 400 * 240 * 4].into(), 400, 240),
                1280. / height as f32,
                1280. / height as f32,
            );
            let row = height - 3;
            (0..1280)
                .filter(|&x| shot.pixel(x, row).unwrap().red() > 0)
                .count()
        };
        for (aspect, height) in [(5. / 3., 768), (1.6, 800)] {
            let mut ui = Ui::new(None, aspect).unwrap();
            ui.update(&sheet, 1, None);
            assert_eq!(below(&ui, height), 520, "{aspect}");
            let View::Status(s) = &sheet else {
                unreachable!()
            };
            let mut last = 520;
            for age in 0..12 {
                let view = View::RosterExit {
                    sheet: s.clone(),
                    age,
                };
                ui.update(&view, 2 + u64::from(age), None);
                let now = below(&ui, height);
                assert!(now <= last, "{age}");
                last = now;
            }
            assert_eq!(last, 0);
        }
        // There is no room below it here.
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        ui.update(&sheet, 1, None);
        assert_eq!(ui.sheets().count(), 1);
    }

    #[test]
    fn unavailable_slot_allows_inspection_without_confirming() {
        for (phase, from, to, expected) in [
            (6, Cell::Stock(0), Cell::Stock(1), Pad::RIGHT),
            (6, Cell::Stock(1), Cell::Stock(1), Pad::empty()),
            (6, Cell::Stock(2), Cell::Stock(2), Pad::A),
            (6, Cell::Stock(2), Cell::Party(2), Pad::empty()),
            (4, Cell::Party(2), Cell::Party(2), Pad::A),
            (4, Cell::Party(2), Cell::Stock(2), Pad::empty()),
        ] {
            let mut pad = InputState::default();
            Controls::default().apply(
                &swap(phase, from, false),
                &mut pad,
                Some(Intent::Roster(to)),
            );
            assert_eq!(pad.buttons, expected);
        }
    }
}
#[cfg(test)]
mod history_tests {
    use super::*;

    #[test]
    fn history_pulse_repaints_only_the_visible_selection_and_leaves_clicks_intact() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let page = |selected, sort| {
            View::Status(Status {
                turn: None,
                tag: "history",
                name: String::new(),
                row: selected,
                help: Default::default(),
                keys: vec![],
                content: Content::History {
                    first: 4,
                    entries: vec![(17, 12); 40],
                    selected,
                    sort,
                },
            })
        };
        let last = page(39, None);
        let point = (486. / 1280., 605. / 720.);
        for t in 1..=4 {
            ui.animation[1] |= ui.history_flash.sample(t, Some(0.8));
            ui.update(&last, t, None);
            assert_eq!(ui.hit(point, false), Some(Intent::History(39)));
            assert_eq!(
                ui.hit((4. / 1280., 251. / 720.), false),
                Some(Intent::History(4))
            );
        }
        assert_eq!(ui.damage, Some([[369, 570, 489, 608]]));
        let patched = ui.canvas.clone();
        ui.hints_changed = true;
        ui.update(&last, 5, None);
        assert_eq!(ui.damage, None);
        assert!(patched.data() == ui.canvas.data());
        ui.update(&page(4, None), 6, None);
        assert_eq!(ui.damage, None);
        let pixel = |x, y| &ui.canvas.data()[(y * 1280 + x) * 4..][..3];
        assert!(pixel(4usize, 251usize)[1] > 240);
        assert!(pixel(370usize, 571usize)[1] < 230);
        assert!(ui.history_flash.sample(7, None));
        ui.update(&page(4, Some(0)), 7, None);
        assert_ne!(ui.hit(point, false), Some(Intent::History(39)));
        assert!(!ui.history_flash.sample(8, Some(0.4)));
    }
}

#[cfg(test)]
mod dismissal_tests {
    use super::*;
    #[test]
    fn dismiss_buttons_require_live_answers() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        for (i, answers) in [vec![], vec!["Delete".into(), "Cancel".into()], vec![]]
            .into_iter()
            .enumerate()
        {
            let unit = Hero {
                species: 17,
                name: "Centaur".into(),
                level: 6,
                hp: 139,
                max_hp: 139,
                mp: 28,
                max_mp: 28,
                smirk: false,
                ailments: 0,
                unit: 1,
            };
            let view = View::Status(Status {
                turn: None,
                tag: if i == 1 {
                    "delete_confirm"
                } else {
                    "delete_prompt"
                },
                name: unit.name.clone(),
                row: 0,
                help: Default::default(),
                keys: Vec::new(),
                content: Content::Dismiss { unit, answers },
            });
            ui.update(&view, i as u64 + 1, None);
            for j in 0..2 {
                assert_eq!(
                    ui.hit((100. / 1280., (345. + 50. * j as f32) / 720.), false),
                    (i == 1).then_some(Intent::Choice(j))
                );
            }
            assert_eq!(ui.hit((128. / 1280., 265. / 720.), false), None);
        }
    }
}
