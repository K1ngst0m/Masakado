use super::*;
use crate::{camp::Camp, stock::Cell};

pub(super) struct Panel {
    pub(super) backdrop: Pixmap,
    full: Option<Pixmap>,
    keyboard: Option<Pixmap>,
}

impl Panel {
    pub(super) fn new(art: &crate::iv_art::Atlas, aspect: f32) -> Self {
        let (w, h) = extent(aspect);
        let mut bg = Pixmap::new(w, h).unwrap();
        bg.fill(tiny_skia::Color::from_rgba8(9, 13, 15, 255));
        art.sprite(&mut bg, "commonbg", 0, 0, [0, 0, w as i32, h as i32], 1.);
        // Keep the original digital pattern visible in the gutters too.
        for (i, p) in bg.data_mut().chunks_exact_mut(4).enumerate() {
            let y = i / w as usize;
            let shade = if y % 4 == 0 { 3 } else { 0 };
            let value = (p[0] as u16 * 3 / 10) as u8;
            p[0] = value.saturating_sub(shade + 6);
            p[1] = value + 6 - shade;
            p[2] = value + 9 - shade;
        }
        let x = (w - 1280) / 2;
        let y = (h - 720) / 2;
        let backdrop = bg
            .clone_rect(tiny_skia::IntRect::from_xywh(x as i32, y as i32, 1280, 720).unwrap())
            .unwrap();
        Self {
            backdrop,
            keyboard: None,
            full: ((x | y) != 0).then_some(bg),
        }
    }
}
impl Ui {
    pub fn layer(&self) -> &Pixmap {
        if matches!(
            self.previous,
            View::Camp(_) | View::Inventory(_) | View::Challenges(_) | View::Apps(_)
        ) {
            if let Some(bg) = &self.panel.full {
                return bg;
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
        let revision = self.revision;
        self.paint(view, frame, pad);
        if revision == self.revision {
            return;
        }
        if self.damage.is_none() {
            self.draw_hints();
        }
        let Some(full) = &mut self.panel.full else {
            return;
        };
        let (w, h) = (full.width(), full.height());
        let (x, y) = ((w - 1280) / 2, (h - 720) / 2);
        let full = match view {
            View::Camp(_) | View::Inventory(_) | View::Challenges(_) | View::Apps(_) => full,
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
            _ => return,
        };
        let [[l, t, r, b]] = self.damage.unwrap_or([[0, 0, 1280, 720]]);
        if self.damage.is_some() {
            self.damage = Some([[l + x, t + y, r + x, b + y]]);
        }
        for row in t..b {
            let dst = (((row + y) * w + l + x) * 4) as usize;
            let src = ((row * 1280 + l) * 4) as usize;
            let len = ((r - l) * 4) as usize;
            full.data_mut()[dst..dst + len].copy_from_slice(&self.canvas.data()[src..src + len]);
        }
    }
    fn band(&mut self, y: i32, label: &str, counts: Option<(usize, usize)>) {
        self.rect([42, y, 1196, 34], 0x11181d, 255);
        self.art.sprite(
            &mut self.canvas,
            "partypanel",
            0,
            30,
            [42, y, 598, 34],
            0.62,
        );
        self.art.sprite(
            &mut self.canvas,
            "partypanel",
            0,
            31,
            [640, y, 598, 34],
            0.62,
        );
        self.rect([42, y, 1196, 1], 0xc0d3d5, 225);
        self.rect([42, y + 33, 1196, 1], 0x95b4b5, 200);
        self.text([544, y + 1, 192, 34], 0x060a0b, 29., label);
        self.text([544, y - 1, 192, 34], PAPER, 29., label);
        if let Some((n, cap)) = counts {
            self.rect([708, y + 1, 96, 32], INK, 244);
            self.text([708, y, 96, 33], GOLD, 27., &format!("{n} / {cap}"));
        }
    }
    pub(super) fn camp(&mut self, c: &Camp) {
        self.heading(c.parent, c.macca);
        self.band(69, "Party", None);
        for i in 0..4 {
            self.camp_cell(
                c,
                Cell::Party(i),
                108,
                98,
                c.members.iter().find(|v| v.0 == i).map(|v| &v.1),
                false,
            );
        }
        if c.parent == "Equip" {
            self.band(216, "Equipped", None);
            for (i, (label, entry)) in c.labels.iter().zip(&c.loadout).enumerate() {
                let active = c.row == i;
                let x = 42 + 604 * i32::from(i >= (c.labels.len() - 4));
                let j = if i < c.labels.len() - 4 {
                    i
                } else {
                    i - (c.labels.len() - 4)
                };
                let y = 258 + 50 * j as i32;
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
                self.hits.push((b, Intent::Camp(i)));
            }
        } else {
            self.band(
                216,
                "Stock",
                Some((c.stock.order.iter().flatten().count(), c.stock.capacity)),
            );
            let rows = c.stock.capacity.div_ceil(4);
            let step = if c.stock.compact {
                (202 / rows.max(3)).min(68)
            } else {
                (202 / rows).min(101)
            };
            for (i, entry) in c.reserves.iter().enumerate() {
                let in_party = c.stock.order[i].is_some_and(|id| c.stock.party.contains(&Some(id)));
                self.camp_cell(
                    c,
                    Cell::Stock(i),
                    255 + (i / 4 * step) as i32,
                    step as i32 - 4,
                    entry.as_ref(),
                    in_party,
                );
            }
        }
        if !c.labels.is_empty() {
            self.commands(&c.labels, c.row, false, c.stock.sort.is_none());
        }
        if let Some(row) = c.stock.sort {
            self.rect([0, 0, 1280, 594], INK, 166);
            self.plate([431, 74, 418, 400], false);
            self.rect([434, 77, 412, 48], GOLD, 255);
            self.text([434, 77, 412, 48], INK, 33., "Sort");
            for (i, label) in ["Level", "Race", "HP", "MP", "Type", "Alphabetic"]
                .iter()
                .enumerate()
            {
                self.row(
                    [435, 128 + 57 * i as i32, 410, 54],
                    label,
                    row == i,
                    32.,
                    Some(Intent::Move(i)),
                );
            }
        }
        self.camp_help(&c.help, &c.keys)
    }
    pub(super) fn inventory(&mut self, v: &crate::camp::Inventory) {
        self.heading("Item", v.macca);
        self.align(
            [660, 7, 202, 43],
            PAPER,
            27.,
            &format!("{} / {}", v.start + v.row + 1, v.total),
            1.,
        );
        let step = if v.list.len() > 10 { 43 } else { 47 };
        self.rect([158, 75, 964, 36], 0xffa800, 255);
        self.align([194, 75, 520, 36], INK, 27., v.title, 0.);
        self.align([916, 75, 176, 36], INK, 25., "On Hand", 1.);
        for active in [false, true] {
            for (i, e) in v
                .list
                .iter()
                .enumerate()
                .filter(|(i, _)| (*i == v.row) == active)
            {
                let y = 111 + i as i32 * step;
                let b = if active {
                    [144, y - 3, 978, step + 6]
                } else {
                    [158, y, 964, step - 1]
                };
                self.destination(b, "", i, active, false);
                let color = if active { LIME } else { INK };
                if active {
                    self.rect([144, y + step + 1, 978, 3], 0xd63512, 255);
                }
                if let Some(icon) = e.icon {
                    self.art
                        .sprite(&mut self.canvas, "icon", 1, icon, [192, y + 6, 32, 32], 1.);
                }
                self.align([231, y, 689, step], color, 32., &e.name, 0.);
                self.rect([944, y + 3, 151, step - 6], 0x121115, 221);
                self.align([947, y, 140, step], PAPER, 30., &e.detail, 1.);
                if v.sort.is_none() {
                    self.hits.push((b, Intent::Move(v.start + i)));
                }
            }
        }
        let origin = if v.sort.is_some() {
            595
        } else {
            128 + step * v.list.len() as i32
        };
        self.rect([158, origin, 964, 98], 0x111518, 246);
        self.rect([158, origin, 4, 98], 0xffaa00, 255);
        for (i, line) in v.help.lines().take(2).enumerate() {
            self.align(
                [177, origin + 5 + i as i32 * 43, 739, 43],
                PAPER,
                31.,
                line,
                0.,
            );
        }
        self.actions_at(
            &v.keys
                .iter()
                .filter(|k| k.1 == "Sort")
                .cloned()
                .collect::<Vec<_>>(),
            1111,
            origin + 25,
        );
        if let Some(index) = v.sort {
            self.rect([0, 0, 1280, 592], INK, 157);
            self.rect([423, 185, 434, 207], INK, 255);
            self.rect([427, 189, 426, 42], 0xffa800, 255);
            self.text([427, 189, 426, 42], INK, 32., "Sort");
            for (i, label) in [
                if v.title == "Expendables" {
                    "Item Type"
                } else {
                    "Type"
                },
                "On Hand",
                "Alphabetic",
            ]
            .iter()
            .enumerate()
            {
                self.destination(
                    [427, 231 + i as i32 * 52, 426, 52],
                    label,
                    i,
                    index == i,
                    true,
                );
            }
        }
    }
    pub(super) fn heading(&mut self, parent: &str, macca: u32) {
        self.balance(parent, "Macca", macca);
    }
    pub(super) fn balance(&mut self, parent: &str, label: &str, value: u32) {
        self.canvas
            .data_mut()
            .copy_from_slice(self.panel.backdrop.data());
        self.rect([0, 0, 1280, 57], 0x030709, 195);
        self.rect([0, 56, 1280, 2], 0x92ba5c, 240);
        self.align([40, 3, 220, 48], PAPER, 40., "Camp", 0.);
        if parent != "Camp" {
            self.align([160, 5, 385, 44], LIME, 32., &format!(" /  {}", parent), 0.);
        }
        self.rect([878, 7, 360, 42], 0xaabfc1, 213);
        self.rect([880, 9, 117, 38], 0x020507, 255);
        self.text([880, 8, 117, 40], GOLD, 29., label);
        self.align([997, 7, 228, 42], 0x05090b, 36., &value.to_string(), 1.);
    }
    pub(super) fn camp_help(&mut self, help: &str, keys: &[Action]) {
        self.rect([0, 594, 1280, 126], 0x020507, 163);
        self.plate([41, 606, 620, 97], false);
        for (i, line) in help.lines().take(2).enumerate() {
            let y = if help.contains('\n') {
                611 + i as i32 * 42
            } else {
                633
            };
            self.align([54, y, 590, 41], PAPER, 30., line, 0.);
        }
        for (i, chunk) in keys
            .rchunks(if keys.len() <= 4 { 2 } else { 3 })
            .enumerate()
        {
            self.actions_at(chunk, 1240, 655 - 51 * i as i32)
        }
    }
    fn camp_cell(
        &mut self,
        c: &Camp,
        cell: Cell,
        y: i32,
        height: i32,
        h: Option<&crate::pages::Hero>,
        deployed: bool,
    ) {
        let col = match cell {
            Cell::Party(i) => i,
            Cell::Stock(i) => i % 4,
        };
        let x = 52 + col as i32 * 300;
        let active = Some(cell) == c.stock.selected;
        let source = Some(cell) == c.stock.source;
        let bounds = [x, y, 276, height];
        if let Some(h) = h {
            if height >= 94 {
                self.card(x, y, h, active);
                self.badges(x + 3, y + 74, h, None);
            } else {
                self.plate(bounds, active);
                let mid = y + height / 2;
                self.art
                    .eye(&mut self.canvas, h.species, [x + 3, mid - 13, 52, 26], 1.);
                self.align(
                    [x + 57, y, 130, height],
                    if h.hp == 0 { 0xff7662 } else { PAPER },
                    25.,
                    &h.name,
                    0.,
                );
                self.align(
                    [x + 186, y, 88, height],
                    GOLD,
                    23.,
                    &format!("Lv.{}", h.level),
                    1.,
                );
            }
            if deployed {
                self.rect(bounds, 0x091115, 95);
                self.rect([x + 2, y + height - 27, 62, 25], 0x030506, 245);
                self.text([x + 2, y + height - 27, 62, 25], PAPER, 21., "Party");
            }
        } else {
            self.rect(bounds, 0x071115, 138);
            self.art
                .sprite(&mut self.canvas, "partypanel", 2, 0, bounds, 0.12);
            if matches!(cell, Cell::Party(_)) || active {
                self.art.sprite(
                    &mut self.canvas,
                    "partypanel",
                    0,
                    14,
                    [x + 74, y + height / 2 - 20, 128, 40],
                    0.9,
                );
            } else {
                self.rect([x + 121, y + height / 2 - 1, 34, 2], 0xd4e3ed, 94);
            }
        }
        if c.stock.selected.is_some()
            && matches!(
                (c.stock.phase, cell),
                (8, _) | (4, Cell::Party(1..=3)) | (6, Cell::Stock(_))
            )
        {
            self.hits.push((bounds, Intent::Roster(cell)));
        }
        if active || source {
            let edge = if active { LIME } else { GOLD };
            self.rect([x - 3, y - 2, 282, height + 4], edge, 42);
            for b in [
                [x - 3, y - 2, 282, 3],
                [x - 3, y + height - 1, 282, 3],
                [x - 3, y, 3, height],
                [x + 276, y, 3, height],
            ] {
                self.rect(b, edge, 255);
            }
        }
    }
}
