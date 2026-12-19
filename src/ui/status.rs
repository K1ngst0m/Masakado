use super::*;
use crate::{
    status::{Content, Status},
    stock::Cell,
};

impl Ui {
    pub(super) fn status(&mut self, v: &Status) {
        let (title, right) = match &v.content {
            Content::Roster { grid, .. } => (
                "Status",
                format!(
                    "Stock     {} / {}",
                    grid.order.iter().flatten().count(),
                    grid.capacity
                ),
            ),
            Content::Skills { .. } => ("Skills", v.name.clone()),
            Content::Equipment(_) => ("Equipment", v.name.clone()),
            Content::History { .. } => ("Fusion History", v.name.clone()),
            Content::Profile { total, .. } => (
                "Profile",
                format!("{}     {} / {}", v.name, (v.row + 8).min(*total), total),
            ),
        };
        self.sheet_header(title, &right);
        match &v.content {
            Content::Roster { slots, grid } => {
                let rows = grid.capacity.div_ceil(4) as i32;
                let step = ((541 - 263) / rows.max(1)).min(if grid.compact { 58 } else { 91 });
                for (i, h) in slots.iter().enumerate() {
                    let x = 756 + 125 * (i % 4) as i32;
                    let (y, height, cell) = if i < 4 {
                        (145, 74, Cell::Party(i))
                    } else {
                        (
                            263 + ((i - 4) / 4) as i32 * step,
                            step - 3,
                            Cell::Stock(i - 4),
                        )
                    };
                    let b = [x, y, 121, height];
                    let active = grid.selected == Some(cell);
                    self.plate(b, active);
                    if let Some(h) = h {
                        let fg = if h.hp == 0 {
                            0xff786a
                        } else if active {
                            LIME
                        } else {
                            PAPER
                        };
                        if height >= 51 {
                            self.art
                                .eye(&mut self.canvas, h.species, [x + 5, y + 4, 54, 27], 1.);
                            self.align(
                                [x + 59, y + 3, 57, 27],
                                GOLD,
                                21.,
                                &format!("Lv.{}", h.level),
                                1.,
                            );
                            self.text([x + 3, y + 28, 115, 26], fg, 24., &h.name);
                            if height >= 72 {
                                let deployed = matches!(cell,Cell::Stock(j) if grid.party.contains(&grid.order[j]));
                                if deployed {
                                    self.text([x + 3, y + 54, 115, 19], GOLD, 19., "Party");
                                } else {
                                    self.text(
                                        [x + 3, y + 54, 115, 19],
                                        0xbde9d5,
                                        20.,
                                        &format!("HP {}", h.hp),
                                    );
                                }
                            }
                        } else {
                            self.text([x + 4, y, 113, height], fg, 22., &h.name);
                        }
                    } else {
                        self.text(b, 0xa1aaac, 26., "—");
                    }
                    if grid.sort.is_none() {
                        self.hits.push((b, Intent::Roster(cell)));
                    }
                }
                for (y, title) in [(110, "Party"), (228, "Stock")] {
                    self.rect([755, y, 497, 31], GOLD, 255);
                    self.text([755, y, 497, 31], INK, 26., title);
                }
                if let Some(row) = grid.sort {
                    let labels =
                        ["Level", "Race", "HP", "MP", "Type", "Alphabetic"].map(String::from);
                    self.shop_menu(&labels, row, "Sort");
                }
            }
            Content::Skills { entries, .. } | Content::Equipment(entries) => {
                let footer = matches!(&v.content, Content::Skills { hero: false, .. });
                let step = if footer { 43 } else { 51 };
                for (i, e) in entries.iter().enumerate() {
                    let shift = if i == v.row { 10 } else { 0 };
                    let b = [766 - shift, 110 + i as i32 * step, 485 + shift, step - 2];
                    self.move_row(e, b, i == v.row);
                    self.hits.push((b, Intent::Move(i)));
                }
                if let Content::Skills {
                    future,
                    hero: false,
                    ..
                } = &v.content
                {
                    self.rect([756, 458, 495, 34], GOLD, 255);
                    self.text([756, 458, 495, 34], INK, 26., "Learnable Skills");
                    if future.is_empty() {
                        self.text([756, 497, 495, 42], PAPER, 27., "None");
                    }
                    for (i, icon) in future.iter().enumerate() {
                        let x = 758 + i as i32 * 61;
                        self.plate([x, 497, 58, 40], false);
                        if let Some(icon) = icon {
                            self.art.sprite(
                                &mut self.canvas,
                                "icon",
                                1,
                                *icon,
                                [x + 4, 503, 28, 28],
                                1.,
                            );
                        }
                        self.text([x + 32, 497, 23, 40], PAPER, 28., "?");
                    }
                }
            }
            Content::History {
                entries,
                selected,
                sort,
            } => {
                if entries.is_empty() {
                    self.plate([765, 285, 482, 69], false);
                    self.text([765, 285, 482, 69], PAPER, 29., "No fusion history");
                }
                let first = selected / 36 * 36;
                for (i, &(id, times)) in entries.iter().enumerate().skip(first).take(36) {
                    let x = 756 + (i % 4) as i32 * 125;
                    let y = 110 + ((i - first) / 4) as i32 * 48;
                    let b = [x, y, 122, 45];
                    self.plate(b, i == *selected);
                    self.art
                        .eye(&mut self.canvas, id, [x + 6, y + 6, 64, 32], 1.);
                    self.text([x + 71, y, 50, 45], PAPER, 23., &format!("×{times}"));
                    if sort.is_none() {
                        self.hits.push((b, Intent::History(i)));
                    }
                }
                if let Some(row) = sort {
                    self.shop_menu(
                        &["Race", "Summons", "Level", "Alphabetic"].map(String::from),
                        *row,
                        "Sort",
                    );
                }
            }
            Content::Profile { lines, total } => {
                self.plate([756, 110, 502, 432], false);
                for (i, line) in lines.iter().enumerate() {
                    self.align([772, 123 + 49 * i as i32, 465, 48], PAPER, 28., line, 0.);
                }
                if *total > 8 {
                    self.rect([1245, 115, 6, 420], 0x435357, 255);
                    self.rect(
                        [
                            1245,
                            115 + (420 * v.row / total) as i32,
                            6,
                            (420 * 8 / total) as i32,
                        ],
                        GOLD,
                        255,
                    );
                    for (y, pad) in [(110, Pad::UP), (326, Pad::DOWN)] {
                        self.hits.push(([756, y, 502, 216], Intent::Key(pad)));
                    }
                }
            }
        }
        if v.help.iter().any(|line| !line.is_empty()) {
            self.travel_help([20, 562, 1238, 77], &v.help);
        }
        self.actions_at(&v.keys, 1258, 654);
        if v.tag == "status_transition" {
            self.hits.clear();
        }
    }
}
