use super::*;
use crate::{
    pages::Hero,
    status::{Content, Status},
    stock::{Cell, Stock},
};
impl Ui {
    pub(super) fn status(&mut self, v: &Status) {
        match &v.content {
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
                self.sheet_roster(slots, grid);
            }
            Content::Skills { entries, .. } | Content::Equipment(entries) => {
                let skills = matches!(v.content, Content::Skills { .. });
                self.sheet_label(if skills { "Skills" } else { "Equipment" }, &v.name);
                let step = if matches!(v.content, Content::Skills { hero: false, .. }) {
                    36
                } else {
                    45
                };
                for (i, e) in entries.iter().enumerate() {
                    let x = if i == v.row { 0 } else { 12 };
                    let b = [x, 248 + i as i32 * step, 520 - x, step - 1];
                    self.move_row(e, b, i == v.row);
                    self.hits.push((b, Intent::Move(i)));
                }
                if let Content::Skills {
                    future,
                    hero: false,
                    ..
                } = &v.content
                {
                    self.rect([0, 537, 520, 29], 0xffa400, 255);
                    self.align([8, 537, 490, 29], INK, 24., "Learnable Skills", 0.);
                    if future.is_empty() {
                        self.text([0, 566, 520, 42], PAPER, 24., "None");
                    }
                    for (i, icon) in future.iter().take(8).enumerate() {
                        let x = 4 + i as i32 * 64;
                        if let Some(icon) = icon {
                            self.art.sprite(
                                &mut self.canvas,
                                "icon",
                                1,
                                *icon,
                                [x + 3, 573, 28, 28],
                                1.,
                            );
                        }
                        self.text([x + 31, 567, 30, 42], PAPER, 25., "?");
                    }
                }
            }
            Content::History {
                entries,
                selected,
                first,
                sort,
            } => {
                self.rect([0, 216, 520, 504], 0, 255);
                self.art
                    .sprite(&mut self.canvas, "status", 1, 184, [164, 222, 192, 18], 1.);
                if sort.is_none() {
                    self.tab_arrows(&v.keys);
                }
                self.art
                    .sprite(&mut self.canvas, "commonbg", 0, 0, [0, 248, 520, 363], 1.);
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
                    let x = 3 + (i % 4) as i32 * 122;
                    let y = 250 + ((i - first) / 4) as i32 * 40;
                    let b = [x, y, 120, 38];
                    let on = i == *selected;
                    self.rect(b, if on { 0 } else { 0xdddddd }, 226);
                    self.art
                        .eye(&mut self.canvas, id, [x + 3, y + 3, 64, 32], 1.);
                    self.iv_number(
                        [x + 69, y + 8, 48, 22],
                        if on { 0xffffff } else { 0 },
                        &format!("×{times}"),
                        1.,
                    );
                    if on {
                        self.rect([x, y + 35, 120, 3], 0xc3080a, 255);
                    }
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
            }
        }
        if matches!(v.content, Content::Dismiss { .. }) {
            self.actions_at(&v.keys, 515, 438);
        } else if matches!(v.content, Content::Profile { .. }) {
            self.actions_at(&v.keys, 515, 676);
        } else {
            self.sheet_footer(&v.help, &v.keys);
        }
        if v.tag == "status_transition" {
            self.hits.clear();
        }
    }
}

impl Ui {
    fn sheet_roster(&mut self, slots: &[Option<Hero>], grid: &Stock) {
        // Keep the guest's ability sheet, resistances and full portrait.
        // The roster only occupies the area below its vitals.
        let party_h = if grid.compact { 44 } else { 80 };
        let bar = 248 + party_h;
        let top = bar + 29;
        let rows = grid.capacity.div_ceil(4).max(1) as i32;
        let step = ((611 - top) / rows).min(if grid.compact { 44 } else { 82 });
        self.rect([0, 216, 520, 504], 0, 255);
        self.art
            .sprite(&mut self.canvas, "commonbg", 0, 0, [0, 247, 520, 365], 1.);
        for (x, part) in [(0, 30), (260, 31)] {
            self.art.sprite(
                &mut self.canvas,
                "partypanel",
                0,
                part,
                [x, 216, 260, 31],
                1.,
            );
        }
        self.iv_text([0, 216, 520, 30], 0, "Party", 0.5);
        self.rect([0, bar, 520, 27], 0, 255);
        self.iv_name([160, bar + 3, 200, 22], 0xffffff, "Stock", 0.5);
        let n = grid.order.iter().flatten().count();
        self.iv_number(
            [369, bar + 1, 134, 24],
            0xffb000,
            &format!("{n}/{}", grid.capacity),
            1.,
        );
        let mut overlay = Vec::with_capacity(2);
        for (i, slot) in slots.iter().enumerate() {
            let (y, h, cell) = if i < 4 {
                (248, party_h - 2, Cell::Party(i))
            } else {
                (
                    top + (i as i32 / 4 - 1) * step,
                    step - 2,
                    Cell::Stock(i - 4),
                )
            };
            let x = 3 + 129 * (i as i32 % 4);
            let area = [x, y, 127, h];
            let active = grid.selected == Some(cell);
            let source = grid.source == Some(cell);
            let deployed = matches!(cell,Cell::Stock(j) if grid.order[j].is_some() && grid.party.contains(&grid.order[j]));
            let allowed = grid.recipients.is_none_or(|mask| mask & (1 << i) != 0);
            if let Some(unit) = slot {
                self.sheet_unit(area, unit, deployed);
            } else {
                self.rect(area, 0xffffff, 58);
                if i < 4 || active {
                    self.art.sprite(
                        &mut self.canvas,
                        "partypanel",
                        0,
                        14,
                        [x + 9, y + (h - 34) / 2, 109, 34],
                        1.,
                    );
                }
            }
            if !allowed && !source && slot.is_some() {
                self.rect(area, 0x515151, 148);
            }
            if (deployed && grid.recipients.is_none()) || (!allowed && active) {
                self.rect(
                    area,
                    if active { 0x9fff00 } else { 0x737373 },
                    if active { 72 } else { 120 },
                );
            }
            if crate::controls::focusable(grid, cell) {
                self.hits.push((area, Intent::Roster(cell)));
            }
            if active || source {
                overlay.push((active, area));
            }
        }
        // Draw the fixed source first. Its yellow marker must remain at
        // the same logical slot even when the second cursor changes zoom.
        overlay.sort_by_key(|o| o.0);
        for (active, [x, y, w, h]) in overlay {
            if active {
                self.art.sprite(
                    &mut self.canvas,
                    "partypanel",
                    0,
                    16,
                    [x - 9, y - 7, w + 18, h + 14],
                    1.,
                );
            } else {
                self.art
                    .sprite(&mut self.canvas, "partypanel", 0, 78, [x, y, w, h], 1.);
            }
        }
        if let Some(row) = grid.sort {
            self.sheet_sort(&["Level", "Race", "HP", "MP", "Type", "Alphabetic"], row);
        }
    }

    fn sheet_unit(&mut self, b @ [x, y, w, h]: Box2, u: &Hero, deployed: bool) {
        self.rect(b, 0, 255);
        self.art.sprite(&mut self.canvas, "partypanel", 0, 2, b, 1.);
        let compact = h < 58;
        let head = if compact {
            0
        } else if h < 70 {
            18
        } else {
            23
        };
        if !compact {
            self.iv_name([x + 3, y + 2, w - 6, head - 1], 0xffffff, &u.name, 0.5);
        }
        let body = y + head;
        let free = h - head;
        let eye = (free - 17).clamp(18, 26);
        self.unit_eye(u, [x + 4, y + h - 2 - eye, eye * 2, eye]);
        if u.poisoned || u.hp == 0 {
            self.art.sprite(
                &mut self.canvas,
                "icon",
                0,
                if u.poisoned { 2 } else { 8 },
                [x + 4, body, 16, 16],
                1.,
            );
        } else {
            self.art.sprite(
                &mut self.canvas,
                "partypanel",
                0,
                3,
                [x + 4, body + 4, 19, 10],
                1.,
            );
        }
        self.iv_number(
            [x + 22, body + 1, 32, 15],
            0xffffff,
            &u.level.to_string(),
            1.,
        );
        let well = [x + 55, body, w - 57, free - 2];
        self.rect(well, 0xeff0eb, 255);
        self.art
            .sprite(&mut self.canvas, "partypanel", 0, 4, well, 1.);
        if deployed {
            let height = (free - 3).min(31);
            self.art.sprite(
                &mut self.canvas,
                "partypanel",
                0,
                12,
                [x + 57, body + (free - height) / 2, 2 * height, height],
                1.,
            );
            return;
        }
        for (j, (value, max)) in [(u.hp, u.max_hp), (u.mp, u.max_mp)].into_iter().enumerate() {
            let low = j == 0 && crate::pages::low_hp(value, max);
            let line = body + j as i32 * free / 2;
            let height = (free / 2 - 4).min(21);
            self.art.sprite(
                &mut self.canvas,
                "battlelow",
                0,
                6 + j as u16,
                [x + 58, line + (height - 10) / 2, 19, 11],
                1.,
            );
            self.iv_number(
                [x + 78, line, 45, height],
                if low { 0xc00000 } else { 0 },
                &value.to_string(),
                1.,
            );
            let gauge = [x + 60, line + height, 62, 3];
            self.art
                .sprite(&mut self.canvas, "battlelow", 0, 8, gauge, 1.);
            let pixels = 62 * i32::from(value.min(max)) / i32::from(max.max(1));
            if pixels > 0 {
                self.art.sprite(
                    &mut self.canvas,
                    "battlelow",
                    0,
                    if low {
                        11
                    } else if j == 0 {
                        10
                    } else {
                        14
                    },
                    [gauge[0], gauge[1], pixels, 3],
                    1.,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Controls;
    use zakuro_core::services::hid::InputState;

    fn swap(phase: u32, selected: Cell, compact: bool) -> View {
        let grid = Stock {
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
            recipients: Some((1 << 2) | (1 << 6)),
            sort: None,
            phase,
        };
        View::Status(Status {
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
            let stock = at(332., 370.);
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
                poisoned: false,
            };
            let view = View::Status(Status {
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
