use super::*;
use crate::{
    status::{Content, Status},
    stock::Cell,
};
impl Ui {
    pub(super) fn status(&mut self, v: &Status) {
        match &v.content {
            Content::Roster { slots, grid } => {
                self.sheet_label(
                    "Party",
                    &format!(
                        "Stock   {} / {}",
                        grid.order.iter().flatten().count(),
                        grid.capacity
                    ),
                );
                let rows = grid.capacity.div_ceil(4) as i32;
                let step = (248 / rows.max(1)).min(if grid.compact { 54 } else { 83 });
                self.rect([0, 331, 520, 30], 0x403c39, 255);
                self.align([7, 331, 490, 30], PAPER, 24., "Stock", 0.);
                for (i, slot) in slots.iter().enumerate() {
                    let (y, h, cell) = if i < 4 {
                        (249, 80, Cell::Party(i))
                    } else {
                        (
                            364 + (i as i32 / 4 - 1) * step,
                            step - 2,
                            Cell::Stock(i - 4),
                        )
                    };
                    let x = 3 + 129 * (i as i32 % 4);
                    let area = [x, y, 127, h];
                    let on = grid.selected == Some(cell);
                    let deployed = matches!(cell,Cell::Stock(j) if grid.order[j].is_some()&&grid.party.contains(&grid.order[j]));
                    let bg = if on {
                        LIME
                    } else if slot.is_none() {
                        0x272629
                    } else if deployed {
                        0x666469
                    } else {
                        0xe7e4e4
                    };
                    self.rect(area, bg, 255);
                    self.rect(
                        [x + 2, y + 2, 123, h - 4],
                        if on { 0x090909 } else { bg },
                        255,
                    );
                    if let Some(unit) = slot {
                        let fg = if unit.hp == 0 {
                            if on {
                                0xff7156
                            } else {
                                0x990900
                            }
                        } else if on {
                            LIME
                        } else if deployed {
                            PAPER
                        } else {
                            INK
                        };
                        let name_y = if h > 58 {
                            self.art.eye(
                                &mut self.canvas,
                                unit.species,
                                [x + 4, y + 4, 58, 29],
                                if deployed { 0.7 } else { 1. },
                            );
                            self.text(
                                [x + 62, y + 3, 64, 29],
                                fg,
                                21.,
                                if deployed {
                                    "Party"
                                } else if unit.hp == 0 {
                                    "KO"
                                } else {
                                    ""
                                },
                            );
                            if !deployed && unit.hp > 0 {
                                self.text(
                                    [x + 62, y + 3, 64, 29],
                                    fg,
                                    20.,
                                    &format!("Lv.{}", unit.level),
                                );
                            }
                            y + 32
                        } else {
                            y + 2
                        };
                        self.align(
                            [x + 3, name_y, 122, (y + h - name_y - 14).min(28)],
                            fg,
                            23.,
                            &unit.name,
                            0.,
                        );
                        for (j, (value, max, color)) in [
                            (unit.hp, unit.max_hp, 0xffb623),
                            (unit.mp, unit.max_mp, 0x37c8ff),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let bar = y + h - 14 + 5 * j as i32;
                            self.rect([x + 5, bar, 117, 4], 0x373439, 255);
                            let length = 117 * i32::from(value) / i32::from(max.max(1));
                            if length > 0 {
                                self.rect([x + 5, bar, length, 4], color, 255);
                            }
                        }
                        if deployed && h <= 58 {
                            self.rect([x + 2, y + 1, 3, h - 3], GOLD, 255);
                        }
                    } else {
                        self.text(area, if on { LIME } else { 0x88878b }, 24., "—");
                    }
                    if grid.sort.is_none() {
                        self.hits.push((area, Intent::Roster(cell)));
                    }
                }
                if let Some(row) = grid.sort {
                    self.sheet_sort(&["Level", "Race", "HP", "MP", "Type", "Alphabetic"], row);
                }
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
                sort,
            } => {
                self.sheet_label("Fusion History", &v.name);
                if entries.is_empty() {
                    self.text([0, 358, 520, 64], PAPER, 28., "No fusion history");
                }
                let first = selected / 36 * 36;
                for (i, &(id, times)) in entries.iter().enumerate().skip(first).take(36) {
                    let x = 2 + (i % 4) as i32 * 129;
                    let y = 250 + ((i - first) / 4) as i32 * 40;
                    let b = [x, y, 127, 38];
                    self.plate(b, i == *selected);
                    self.art
                        .eye(&mut self.canvas, id, [x + 5, y + 3, 64, 32], 1.);
                    self.text([x + 69, y, 57, 38], PAPER, 22., &format!("×{times}"));
                    if sort.is_none() {
                        self.hits.push((b, Intent::History(i)));
                    }
                }
                if let Some(row) = sort {
                    self.sheet_sort(&["Race", "Summons", "Level", "Alphabetic"], *row);
                }
            }
            Content::Profile { lines, total } => {
                self.sheet_label(
                    "Profile",
                    &format!("{} / {}", (v.row + 8).min(*total), total),
                );
                self.rect([0, 247, 520, 365], PAPER, 255);
                for (i, line) in lines.iter().enumerate() {
                    self.align([9, 249 + 45 * i as i32, 493, 45], INK, 27., line, 0.);
                }
                if *total > 8 {
                    self.rect([508, 249, 7, 360], 0xaca7a9, 255);
                    self.rect(
                        [
                            508,
                            249 + (360 * v.row / total) as i32,
                            7,
                            (360 * 8 / total) as i32,
                        ],
                        INK,
                        255,
                    );
                    for (y, pad) in [(247, Pad::UP), (429, Pad::DOWN)] {
                        self.hits.push(([0, y, 520, 182], Intent::Key(pad)));
                    }
                }
            }
        }
        self.sheet_footer(&v.help, &v.keys);
        if v.tag == "status_transition" {
            self.hits.clear();
        }
    }
}
