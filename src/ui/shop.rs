use super::{destinations::Look, ink::Strike, *};

// Derive every numeric cell from the stationary right edge. A selected row
// extends to the left, without moving its numbers or the comparison above it.
#[derive(Clone, Copy)]
struct Columns {
    width: i32,
    stat: i32,
    change: i32,
    value: i32,
}

impl Columns {
    fn for_shop(v: &crate::shop::Shop) -> Self {
        let fitting = v.fitting || v.equipment;
        let guns = v.items.iter().any(|i| i.gun_range.is_some());
        // Swords in Equip already use the last value field for the change.
        // Gun target/hits and shop prices need an independent column.
        let compare = fitting
            && v.equipped.as_ref().is_some_and(|e| e.power.is_some())
            && (!v.equipment || guns);
        Self {
            width: if fitting { 648 } else { 498 },
            stat: if fitting { 96 } else { 66 },
            change: if compare { 90 } else { 0 },
            value: if fitting { 146 } else { 120 },
        }
    }

    fn stat_left(self, right: i32) -> i32 {
        right - 69 - self.value - self.change - self.stat
    }
}

fn change(value: u32, equipped: u32) -> String {
    match i64::from(value) - i64::from(equipped) {
        0 => "0".into(),
        delta => format!("{delta:+}"),
    }
}

/// A lower-screen page on the main screen: where its corner lands, and how
/// far one of its pixels reaches each way.
#[derive(Clone, Copy)]
pub(super) struct Lower {
    x: i32,
    y: i32,
    wide: f32,
    tall: f32,
}

// Beside the merchant.
const COUNTER: Lower = Lower {
    x: 698,
    y: 115,
    wide: 1.7,
    tall: 1.7,
};
// Wider than tall, to line up with the stats above it.
const WARES: Lower = Lower {
    x: 20,
    y: crate::shop::FITTING_TOP,
    wide: 2.09,
    tall: 1.85,
};

impl Lower {
    fn at(self, l: f32, t: f32, r: f32, b: f32) -> Box2 {
        let [l, r] = [l, r].map(|v| self.x + (v * self.wide).round() as i32);
        let [t, b] = [t, b].map(|v| self.y + (v * self.tall).round() as i32);
        [l, t, r - l, b - t]
    }

    /// The same place, for a picture that has to keep its shape.
    fn mark(self, l: f32, t: f32, r: f32, b: f32) -> Box2 {
        let [x, y, w, h] = self.at(l, t, r, b);
        let own = ((r - l) * self.tall).round() as i32;
        [x + (w - own) / 2, y, own, h]
    }

    fn down(self, rows: f32) -> Self {
        Self {
            y: self.y + (rows * self.tall).round() as i32,
            ..self
        }
    }
}

/// The page and the top of its raised row, where a light runs along the edge.
fn raised(v: &crate::shop::Shop) -> Option<(Lower, f32)> {
    let row = 16. * v.row as f32;
    match v.tag {
        _ if v.row >= v.items.len() => None,
        _ if v.equipment => None,
        "shop_appraise" | "shop_list" | "shop_quantity" | "shop_open" => {
            let (o, top) = sheet(v);
            Some((o, top - 4. + row))
        }
        _ => None,
    }
}

/// A merchant's page and the top of its first row.
fn sheet(v: &crate::shop::Shop) -> (Lower, f32) {
    if v.fitting {
        (WARES, 44.)
    } else {
        (COUNTER, 28.)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Ware {
    Worn,
    Shelf,
    Raised,
}

/// How much of the equipment list shows, while it opens or makes room for
/// the merchant's words.
#[derive(Clone, Copy, Default)]
pub(super) struct Reveal {
    page: Page,
    level: u32,
    tick: u64,
    // Opened from nothing, not from the row that stays during dialogue.
    whole: bool,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Page {
    #[default]
    Absent,
    List,
    Row,
}

impl Page {
    fn of(v: &crate::shop::Shop) -> Self {
        if v.equipment || v.tag == "shop_home" {
            Self::Absent
        } else if v.fitting && v.message() {
            Self::Row
        } else {
            Self::List
        }
    }
}

impl Reveal {
    const FULL: u32 = 8;

    /// Pass every guest display tick. True while there is a step to repaint.
    pub(super) fn sample(&mut self, view: &View, tick: u64) -> bool {
        let page = match view {
            View::Shop(v) => Page::of(v),
            _ => Page::Absent,
        };
        let passed = tick.saturating_sub(self.tick).min(Self::FULL.into()) as u32;
        self.tick = tick;
        if page != self.page {
            self.whole = self.page == Page::Absent;
            if self.whole || page == Page::Absent {
                self.level = 0;
            }
            self.page = page;
            return true;
        }
        let old = self.level;
        self.level = match page {
            Page::List => (old + passed).min(Self::FULL),
            _ => old.saturating_sub(passed),
        };
        old != self.level
    }

    fn level(self, page: Page) -> u32 {
        match page {
            _ if page == self.page => self.level,
            Page::List => Self::FULL,
            _ => 0,
        }
    }
}

/// Where the keys under the fitting page go, and whether the game's dark bar,
/// 219 to 233 rows down its picture, is all behind them. It moves with the
/// height of the picture, but the page above the keys does not.
fn key_shelf(height: i32) -> (i32, bool) {
    let at = |row: i32| 360 - height / 2 + row * height / 240;
    let (top, end) = (at(219), at(233));
    let y = ((top + end) / 2 - 20).clamp(674, 680);
    (y, top <= y + 1 && y + 39 <= end)
}

fn x_end(o: Lower) -> i32 {
    let [x, _, w, _] = o.at(0., 0., 320., 1.);
    x + w
}

impl Ui {
    fn shop_quantity(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        quote: crate::shop::Quote,
        editable: bool,
    ) {
        self.rect([x, y, width, 59], INK, 249);
        let offset = (width - 520) / 2;
        self.iv_text([x + 12, y + 15, 176, 30], PAPER, "Quantity", 0.);
        self.iv_number(
            [x + offset + 305, y + 11, 107, 36],
            PAPER,
            &format!("{}/{}", quote.amount, quote.limit),
            0.5,
        );
        if editable {
            for (dx, icon, key) in [(202, "−", Pad::DOWN), (425, "+", Pad::UP)] {
                let b = [x + offset + dx, y + 4, 85, 51];
                self.rect(b, 0xffa600, 255);
                self.text(b, INK, 36., icon);
                self.hits.push((b, Intent::Key(key)));
            }
        }
    }
    fn shop_help(&mut self, x: i32, y: i32, width: i32, lines: &[String; 2]) {
        let count = if !lines[1].is_empty() {
            2
        } else if !lines[0].is_empty() {
            1
        } else {
            return;
        };
        let height = 7 + count * 28;
        self.silver_paper([x, y, width, height]);
        self.rect([x + 6, y, 3, height - 1], 0xffa400, 255);
        for (j, line) in lines.iter().take(count as usize).enumerate() {
            self.iv_text(
                [x + 16, y + 4 + j as i32 * 28, width - 29, 26],
                0x151515,
                line,
                0.,
            );
        }
    }

    // The lower screen's help under its menus: fine stripes, darker at both
    // ends, and dark letters set wide.
    fn striped_help(&mut self, [x, y, w]: [i32; 3], lines: &[String; 2]) {
        let count = lines.iter().filter(|s| !s.is_empty()).count() as i32;
        if count == 0 {
            return;
        }
        let o = Lower {
            x,
            y,
            wide: 1.7,
            tall: 1.7,
        };
        let zoom = self.canvas.zoom;
        let height = 14 + 28 * count;
        let [left, top, wide, tall] = self.canvas.place([x, y, w, height]);
        let end = (15. * zoom).round() as i32;
        for dy in 0..tall {
            let line = (dy as f32 + 0.5) / (o.tall * zoom);
            let shade = 206 - 17 * (line as u32 % 2);
            for (x, w, shade) in [(left, wide, shade - 9), (left + end, wide - 2 * end, shade)] {
                let band = [x, top + dy, w, 1];
                fill::fill(&mut self.canvas.pixels, band, shade * 0x010101, 255);
            }
        }
        self.rect([x, y, w, 2], 0x313031, 255);
        self.rect([x, y + height - 2, w, 2], 0x313031, 255);
        for (i, line) in lines.iter().filter(|s| !s.is_empty()).enumerate() {
            let b = [x + 22, y + 9 + 28 * i as i32, w - 40, 24];
            self.iv_strike(b, 0x292829, line, 0., Strike::Text, 1.);
        }
    }

    fn shop_menu(&mut self, m: &crate::shop::Menu, x: i32, y: i32, step: i32, look: Look) {
        self.rect(
            [x - 4, y - 4, 430, 44 + m.rows.len() as i32 * step],
            INK,
            245,
        );
        self.rect([x, y, 422, 36], 0xffa400, 255);
        self.text([x, y, 422, 36], INK, 28., m.caption);
        if look == Look::Striped {
            // Paper lines run on from row to row.
            let zoom = self.canvas.zoom;
            let paper = [x, y + 36, 422, m.rows.len() as i32 * step];
            let [left, top, wide, tall] = self.canvas.place(paper);
            for dy in 0..tall {
                let line = ((dy as f32 + 0.5) / (1.7 * zoom)) as u32 % 2;
                let shade = 0xefebef - 0x080808 * line;
                fill::fill(
                    &mut self.canvas.pixels,
                    [left, top + dy, wide, 1],
                    shade,
                    255,
                );
            }
        }
        for (i, s) in m.rows.iter().enumerate() {
            let b = [x, y + 36 + i as i32 * step, 422, step];
            self.menu_row(b, s, i, [i == m.row, true], look);
        }
    }

    // A raised row extends left. Prices, comparison values and quantities
    // stay anchored to the same columns through the transaction.
    fn shop_line(
        &mut self,
        b: Box2,
        item: &crate::shop::Item,
        cols: Columns,
        active: bool,
        page: &crate::shop::Shop,
        summary: bool,
    ) {
        let equipment = page.equipment;
        let equipped = page.equipped.as_ref().filter(|_| !summary);
        let [x, y, w, h] = b;
        let r = x + w;
        let stat_x = cols.stat_left(r);
        let value_x = r - 69 - cols.value;
        let top = y + (h - 24) / 2;
        let foreground = if active { 0xffffff } else { 0x131313 };
        if active {
            self.rect(b, 0, 255);
            self.rect([x, y + h - 2, w, 2], 0xe1000a, 255);
        } else {
            if summary {
                self.rect(b, 0xff9c00, 255);
            } else {
                self.rect([x, y + h - 1, w, 1], 0xffffff, 218);
                self.rect([x, y + h - 2, w, 1], 0x363636, 90);
            }
            if item.power.is_some() {
                self.rect([stat_x, y, cols.stat, h], 0, 29);
            }
            self.rect([r - 69, y, 69, h], 0, 29);
        }
        let badge = if item.new {
            self.art.sprite(
                &mut self.canvas,
                "quest",
                0,
                151,
                [x - 2, top + 3, 55, 18],
                1.,
            );
            self.art
                .sprite(&mut self.canvas, "quest", 0, 150, [x, top + 4, 45, 16], 1.);
            54
        } else if item.worn {
            self.iv_name(
                [x + 3, top + 1, 20, 22],
                if active { LIME } else { 0x006836 },
                "E",
                0.5,
            );
            25
        } else {
            6
        };
        self.art.sprite(
            &mut self.canvas,
            "icon",
            1,
            item.icon,
            [x + badge, top, 24, 24],
            1.,
        );
        let left = x + badge + 27;
        let end = if item.power.is_some() {
            stat_x - 4
        } else {
            value_x - 1
        };
        self.iv_name([left, top + 1, end - left, 22], foreground, &item.name, 0.);
        let color = |v: u32, base: Option<u32>| match v.cmp(&base.unwrap_or(v)) {
            std::cmp::Ordering::Less => {
                if active {
                    0xff4838
                } else {
                    0xe20000
                }
            }
            std::cmp::Ordering::Greater => {
                if active {
                    0x85ff00
                } else {
                    0x008132
                }
            }
            _ => foreground,
        };
        let armor = equipment && item.armor.is_some();
        let stat = |v: &crate::shop::Item| {
            if armor {
                v.armor.map(|a| u32::from(a[0]))
            } else {
                v.power
            }
        };
        let current = equipped.and_then(stat);
        let number_h = if page.fitting || equipment {
            (h - 3).clamp(21, 29)
        } else {
            24
        };
        let number_top = y + (h - number_h) / 2;
        if let Some(n) = stat(item) {
            self.iv_number(
                [stat_x + 6, number_top, cols.stat - 12, number_h],
                color(n, current),
                &n.to_string(),
                1.,
            );
            if let Some(base) = current.filter(|_| cols.change != 0) {
                // Compare the two weapon records. The top Gun readout is
                // IV's live total and includes the equipped ammunition.
                self.iv_number(
                    [
                        stat_x + cols.stat + 6,
                        number_top,
                        cols.change - 12,
                        number_h,
                    ],
                    color(n, current),
                    &change(n, base),
                    1.,
                );
            }
        }
        let amount = [value_x + 6, top, cols.value - 14, 24];
        if let Some((scope, hits)) = item.gun_range.as_ref().filter(|_| equipment) {
            self.iv_name(
                [value_x + 2, top + 1, cols.value - 48, 22],
                foreground,
                scope,
                0.5,
            );
            self.iv_number([r - 113, top, 42, 24], foreground, hits, 0.5);
        } else if let Some([_, mp]) = item.armor.filter(|_| armor) {
            self.iv_number(
                amount,
                color(
                    mp.into(),
                    equipped.and_then(|v| v.armor).map(|a| a[1].into()),
                ),
                &mp.to_string(),
                1.,
            );
        } else if !summary {
            if equipment {
                if let (Some(power), Some(base)) = (item.power, current) {
                    self.iv_number(
                        [value_x + 6, number_top, cols.value - 14, number_h],
                        color(power, current),
                        &change(power, base),
                        1.,
                    );
                }
            } else {
                let amount = if item.promotion && !page.sale {
                    // Keep the price right aligned even when NEW and SALE coexist.
                    let bx = value_x + 2;
                    let by = top + 3;
                    if self
                        .art
                        .sprite(&mut self.canvas, "shop", 0, 148, [bx, by, 55, 18], 1.)
                    {
                        self.art.sprite(
                            &mut self.canvas,
                            "shop",
                            0,
                            150,
                            [bx + 1, by + 1, 53, 16],
                            1.,
                        );
                        self.art.sprite(
                            &mut self.canvas,
                            "shop",
                            0,
                            147,
                            [bx + 10, by + 3, 40, 12],
                            1.,
                        );
                    } else {
                        self.rect([bx, by, 55, 18], 0xef1821, 255);
                        self.iv_name([bx, by, 55, 18], PAPER, "SALE", 0.5);
                    }
                    [value_x + 59, top, cols.value - 67, 24]
                } else {
                    amount
                };
                self.iv_number(
                    amount,
                    if active { 0xffffff } else { 0x444444 },
                    &item.price.to_string(),
                    1.,
                );
            }
        }
        self.iv_number(
            [r - 65, top, 59, 24],
            if active { 0xffb000 } else { 0x774300 },
            &item.have.to_string(),
            1.,
        );
    }

    // The game's captions are pictures of English words.
    fn lower_caption(&mut self, b: Box2, index: u16, tone: u32, label: &str) {
        if self.translate || !self.art.sprite(&mut self.canvas, "shop", 0, index, b, 1.) {
            self.iv_name(b, tone, label, 0.5);
        }
    }

    // Ruled paper with darker columns, from the header down to the help.
    fn lower_paper(&mut self, o: Lower, start: f32, top: f32, columns: &[(f32, f32, u8)]) {
        let zoom = self.canvas.zoom;
        let [x, y, w, h] = self.canvas.place(o.at(0., start, 320., 188.));
        for dy in 0..h {
            // Fine lines a guest row apart. The paper is lightest halfway.
            let row = start + (dy as f32 + 0.5) / (o.tall * zoom);
            let light = (1. - (row - 118.).abs() / 60.).max(0.) * 8.;
            let line = 9 * (row as u32 % 2);
            let shade = 230 + light.round() as u32 - line;
            let line = [x, y + dy, w, 1];
            fill::fill(
                &mut self.canvas.pixels,
                line,
                shade * 0x010101 - 0x000300,
                255,
            );
        }
        for &(l, r, alpha) in columns {
            self.rect(o.at(l, start, r, 188.), 0, alpha);
        }
        let mut rule = top + 15.;
        while rule < 187. {
            self.rect(o.at(10., rule, 294., rule + 1.), 0xffffff, 255);
            self.rect(o.at(10., rule + 1., 294., rule + 2.), 0, 55);
            rule += 16.;
        }
    }

    fn lower_scroll(&mut self, o: Lower, top: f32, v: &crate::shop::Shop) {
        let start = if v.fitting { top + 4. } else { top + 7. };
        for (index, t) in [(158, start), (159, 174.)] {
            let b = o.mark(300., t, 310., t + 7.);
            self.art.sprite(&mut self.canvas, "status", 1, index, b, 1.);
        }
        let (visible, total) = (v.items.len(), v.count.max(v.items.len()));
        if total == 0 {
            return;
        }
        let (l, r) = (start + 12., 169.);
        self.rect(o.mark(303., l - 1., 307., r + 1.), 0, 255);
        let part = |n: usize| l + (r - l) * n.min(total) as f32 / total as f32;
        let b = o.mark(304., part(v.start), 306., part(v.start + visible));
        self.rect(b, 0xffffff, 255);
    }

    fn lower_text(
        &mut self,
        o: Lower,
        [l, t, r]: [f32; 3],
        tone: u32,
        s: &str,
        align: f32,
        strike: Strike,
    ) {
        let b = o.at(l, t, r, t + strike.height());
        self.iv_strike(b, tone, s, align, strike, o.wide / o.tall);
    }

    fn lower_raise(&mut self, o: Lower, top: f32) -> Box2 {
        for (index, l, r) in [(71, 0., 16.), (73, 16., 282.), (72, 282., 298.)] {
            let b = o.at(l, top - 4., r, top + 26.);
            self.art.sprite(&mut self.canvas, "shop", 0, index, b, 1.);
        }
        let b = o.at(4., top, 294., top + 22.);
        self.rect(b, 0, 255);
        // The light is drawn over this edge.
        self.rect(o.at(4., top + 19., 294., top + 21.), 0xcd0000, 255);
        b
    }

    fn lower_help(&mut self, o: Lower, lines: &[String; 2]) {
        let zoom = self.canvas.zoom;
        let [x, y, w, h] = self.canvas.place(o.at(0., 190., 320., 221.));
        for dy in 0..h {
            let row = 190. + (dy as f32 + 0.5) / (o.tall * zoom);
            let line = row as u32 % 2;
            let edge = (131. - (row - 190.) * 0.6) as u32 - 25 * line;
            let band = [x, y + dy, w, 1];
            fill::fill(&mut self.canvas.pixels, band, edge * 0x010101, 255);
            if row < 220. {
                for (l, r, shade) in [(4., 316., 223 - 17 * line), (13., 306., 230 - 17 * line)] {
                    let [x, _, w, _] = self.canvas.place(o.at(l, 190., r, 191.));
                    let band = [x, y + dy, w, 1];
                    fill::fill(&mut self.canvas.pixels, band, shade * 0x010101, 255);
                }
            }
        }
        self.rect(o.at(0., 188., 320., 189.), 0x313431, 255);
        self.rect(o.at(0., 189., 320., 190.), 0x292829, 255);
        self.rect(o.at(4., 220., 316., 221.), 0x393839, 255);
        for (line, t) in lines.iter().zip([191., 205.]) {
            self.lower_text(o, [14., t, 315.], 0x313031, line, 0., Strike::Text);
        }
    }

    /// The icon and name of a row, which grow and move left when it is raised.
    fn lower_name(&mut self, o: Lower, top: f32, icon: u16, name: &str, tone: u32, raised: f32) {
        if raised == 0. {
            let [x, y, _, h] = o.at(20., top + 2., 32., top + 14.);
            self.art
                .sprite(&mut self.canvas, "icon", 1, icon, [x, y, h, h], 1.);
            self.lower_text(o, [33.8, top + 2., 135.], tone, name, 0., Strike::Small);
            return;
        }
        // Outline the icon, whose own plate is as black as the row.
        let [x, y, _, h] = o.at(20. - raised, top - 1., 32., top + 13.);
        self.art
            .sprite(&mut self.canvas, "shop", 0, 170, [x, y, h, h], 1.);
        let inset = o.tall.round() as i32;
        let b = [x + inset, y + inset, h - 2 * inset, h - 2 * inset];
        self.art.sprite(&mut self.canvas, "icon", 1, icon, b, 1.);
        self.lower_text(
            o,
            [35. - raised, top - 1., 135.],
            tone,
            name,
            0.,
            Strike::Text,
        );
    }

    // The lower screen's appraisal, in its own proportions.
    fn appraisal(&mut self, v: &crate::shop::Shop) {
        let o = COUNTER;
        self.rect(o.at(0., 0., 320., 13.), 0, 255);
        self.rect(o.at(0., 13., 320., 24.), 0xf59400, 255);
        self.rect(o.at(0., 24., 320., 25.), 0x56585b, 255);
        for (index, [l, t, r, b], label, tone) in [
            (201, [0., 2., 96., 12.], "Appraisal", 0xf59400),
            (202, [32., 14., 56., 24.], "Name", 0),
            (203, [187., 14., 229., 24.], "Result", 0),
            (204, [262., 14., 286., 24.], "Have", 0),
        ] {
            self.lower_caption(o.at(l, t, r, b), index, tone, label);
        }
        self.lower_paper(o, 25., 28., &[(134., 149., 110), (258., 290., 58)]);
        let row = v.row;
        for (i, item) in v.items.iter().enumerate().filter(|&(i, _)| i != row) {
            self.appraised(item, i, false);
            let top = 28. + 16. * i as f32;
            self.hits
                .push((o.at(4., top, 294., top + 16.), Intent::Move(v.start + i)));
        }
        // The raised row covers its neighbours, so it also takes their clicks.
        if let Some(item) = v.items.get(row) {
            let b = self.lower_raise(o, 24. + 16. * row as f32);
            self.shop_shine(v, false);
            self.appraised(item, row, true);
            self.hits.push((b, Intent::Move(v.start + row)));
        }
        self.lower_scroll(o, 28., v);
        self.lower_help(o, &v.help);
        let [x, y, w, h] = o.at(0., 0., 320., 221.);
        self.shop_keys(&v.keys, x + w, y + h + 5);
    }

    fn appraised(&mut self, item: &crate::shop::Item, i: usize, active: bool) {
        let o = COUNTER;
        // The raised row spreads its contents.
        let (lift, right) = if active { (2., 4.) } else { (0., 0.) };
        let top = 28. + 16. * i as f32;
        let [dark, price, have] = if active {
            [0xffffff; 3]
        } else {
            [0x101010, 0x5a595a, 0x313431]
        };
        self.lower_name(
            o,
            top,
            item.icon,
            &item.name,
            dark,
            if active { 14. } else { 0. },
        );
        let (arrow, x) = if active {
            (207 | 0x8000, 135.)
        } else {
            (207, 138.)
        };
        for (index, l, t, r, b) in [
            (arrow, x, 4., x + 7., 12.),
            (209, 246. + right, 3., 252. + right, 12.),
        ] {
            let b = o.at(l, top + t - lift, r, top + b - lift);
            self.art.sprite(&mut self.canvas, "shop", 0, index, b, 1.);
        }
        let t = top + 2. - lift;
        let strike = Strike::Figures;
        let amount = item.price.to_string();
        // Clear of the Macca sign, whose outline starts at 246.
        self.lower_text(o, [152., t, 244. + right], price, &amount, 1., strike);
        let count = item.have.to_string();
        self.lower_text(o, [270., t, 287. + right], have, &count, 1., strike);
        // Twice, for the weight of the figures beside it.
        for l in [260.6 + right, 260.9 + right] {
            self.lower_text(o, [l, t + 0.5, l + 9.], have, "x", 0., Strike::Small);
        }
    }

    // The light that runs along the raised row's red edge, right to left.
    pub(super) fn shop_shine(&mut self, v: &crate::shop::Shop, alone: bool) {
        let Some((o, top)) = raised(v) else { return };
        let [x, y, w, h] = o.at(4., top + 19., 294., top + 21.);
        self.rect([x, y, w, h], 0xcd0000, 255);
        let center = 334. - 2.9 * (self.tick % 128) as f32;
        for dx in 0..w {
            let far = (4. + dx as f32 / o.wide - center).abs() / 30.;
            if far < 1. {
                let light = (far * std::f32::consts::FRAC_PI_2).cos();
                self.rect([x + dx, y, 1, h], 0xffffff, (light * 250.) as u8);
            }
        }
        if alone {
            let [x, y, w, h] = place([x, y, w, h], self.canvas.zoom);
            self.damage = Some([[x, y, x + w, y + h].map(|v| v as u32)]);
            self.revision += 1;
        }
    }

    fn wares(&mut self, v: &crate::shop::Shop) {
        let page = Page::of(v);
        let level = self.reveal.level(page);
        if page == Page::Row {
            // The list fades away behind the row that stays.
            if level > 0 {
                self.ware_page(&crate::shop::Shop {
                    tag: "shop_open",
                    menu: None,
                    keys: Vec::new(),
                    ..v.clone()
                });
                self.fade_wares(WARES, 0., level);
            }
            self.frame_wares(WARES);
            return self.ware_page(v);
        }
        let o = sheet(v).0;
        let area = self.frame_wares(o);
        let whole = self.reveal.whole && level < Reveal::FULL;
        let part = if whole {
            level as f32 / Reveal::FULL as f32
        } else {
            1.
        };
        self.slide_in(area, part, |ui| {
            if v.tag == "shop_appraise" {
                ui.appraisal(v);
            } else {
                ui.ware_page(v);
            }
        });
        if level < Reveal::FULL && !whole {
            self.fade_wares(o, 42., level);
        }
    }

    // The page with the keys below it.
    fn frame_wares(&mut self, o: Lower) -> Box2 {
        let [x, y, w, h] = o.at(0., 0., 320., 221.);
        let area = [x - 4, y - 8, w + 8, h + 56];
        self.frame_page(area);
        area
    }

    fn fade_wares(&mut self, o: Lower, top: f32, level: u32) {
        let area = place(o.at(0., top, 320., 221.), self.canvas.zoom);
        let [x, y, w, h] = area.map(|v| v as usize);
        let stride = self.canvas.width() as usize * 4;
        for row in self
            .canvas
            .data_mut()
            .chunks_exact_mut(stride)
            .skip(y)
            .take(h)
        {
            for byte in &mut row[x * 4..(x + w) * 4] {
                *byte = (u32::from(*byte) * level / Reveal::FULL) as u8;
            }
        }
    }

    // The lower screen's lists of goods. Only the change from the piece
    // being worn is added, in the space it leaves before the price.
    fn ware_page(&mut self, v: &crate::shop::Shop) {
        const TONE: u32 = 0xf79600;
        let (o, first) = sheet(v);
        // Dialogue covers the fitting page, which keeps only the chosen row.
        let brief = v.fitting && v.message();
        self.rect(o.at(0., 0., 320., 10.), 0, 255);
        if brief {
            if let Some(q) = v.quote {
                let amount = format!("Quantity {}/{}", q.amount, q.limit);
                self.iv_name(o.at(5., 0., 120., 10.), TONE, &amount, 0.);
                self.iv_name(o.at(190., 0., 272., 10.), TONE, "After purchase", 1.);
                let left = q.projected.to_string();
                self.iv_number(o.at(274., 0., 316., 10.), PAPER, &left, 1.);
            }
        } else {
            let (index, wide) = match v.title {
                "Sword" => (90, 32.),
                "Gun" => (91, 36.),
                "Bullets" => (92, 46.),
                "Head" => (93, 46.),
                "Upper Body" => (94, 46.),
                "Lower Body" => (95, 46.),
                "Accessory" => (96, 80.),
                "All Items" => (97, 64.),
                "Weapon" => (98, 32.),
                "Armor" => (99, 32.),
                _ => (100, 46.),
            };
            let b = o.mark(160. - wide / 2., 0., 160. + wide / 2., 9.);
            self.lower_caption(b, index, TONE, v.title);
            self.neighbours(o, v);
        }
        if !v.fitting {
            self.rect(o.at(0., 9., 320., 10.), 0x633c00, 255);
            self.rect(o.at(0., 10., 320., 20.), TONE, 255);
            self.rect(o.at(271., 9., 293., 20.), 0, 27);
            self.rect(o.at(0., 20., 320., 21.), 0x5a595a, 255);
            let value = if v.sale {
                (138, "Value")
            } else {
                (136, "Price")
            };
            for (index, l, label) in [
                (135, 32., "Name"),
                (value.0, 209., value.1),
                (137, 270., "Have"),
            ] {
                self.lower_caption(o.mark(l, 10., l + 24., 20.), index, 0, label);
            }
            return self.ware_rows(o, first, v);
        }
        let o = if brief {
            o.down(-20.)
        } else {
            self.rect(o.at(0., 9., 320., 10.), 0x633c00, 255);
            self.rect(o.at(0., 10., 320., 30.), TONE, 255);
            for (l, r) in [(135., 171.), (271., 293.)] {
                self.rect(o.at(l, 9., r, 30.), 0, 27);
            }
            if let Some(item) = &v.equipped {
                self.ware(o, 12., item, v, Ware::Worn);
            }
            o
        };
        self.rect(o.at(0., 30., 320., 40.), 0, 255);
        self.rect(o.at(0., 40., 320., 41.), 0x5a595a, 255);
        let (index, l, r, stat) = match v.title {
            "Sword" => (126, 137., 169., "Power"),
            "Gun" | "Bullets" => (0, 136., 170., "Base Power"),
            "Accessory" => (132, 140., 164., "MP"),
            _ => (131, 140., 164., "HP"),
        };
        for (index, l, r, label) in [
            (125, 32., 56., "Name"),
            (index, l, r, stat),
            (0, 172., 206., "Change"),
            (133, 209., 233., "Price"),
            (134, 270., 294., "Have"),
        ] {
            if index == 0 {
                // As heavy as the captions the game has pictures of.
                let [x, y, w, h] = o.at(l, 31., r, 41.);
                for x in [x, x + 1] {
                    self.iv_name([x, y, w, h], TONE, label, 0.5);
                }
            } else {
                self.lower_caption(o.mark(l, 31., r, 41.), index, TONE, label);
            }
        }
        if !brief {
            return self.ware_rows(o, first, v);
        }
        if let Some(item) = v.items.get(v.row) {
            self.lower_raise(o, 40.);
            self.ware(o, 44., item, v, Ware::Raised);
        }
        if let Some(menu) = &v.menu {
            let [x, y, w, h] = o.at(0., 30., 320., 64.);
            let hung = popup::Hung {
                menu: menu.clone(),
                at: [x + (w - 422) / 2, y + h + 6, 42],
                shade: [x, y, w, h],
            };
            let full = popup::Popups::PAGE;
            let part = self.popups.menu.level(true, full) as f32 / full as f32;
            self.rect(hung.shade, INK, (104. * part) as u8);
            self.slide_in(hung.area(), part, |ui| ui.hung_menu(&hung));
            // Beside the question, which reaches down to the speaker.
            let [x, y, step] = hung.at;
            let foot = y + 36 + step * menu.rows.len() as i32;
            let (text, keys): (Vec<_>, Vec<_>) =
                v.keys.iter().cloned().partition(|a| a.1 == "Hide text");
            let right = x + 434 + self.keys_width(&keys).max(self.keys_width(&text));
            self.shop_keys(&text, right, foot - 84);
            self.shop_keys(&keys, right, foot - 40);
            self.popups.hung = Some(hung);
        } else {
            self.leave_menu();
        }
        if v.menu.is_none() {
            self.actions_at(&v.keys, x_end(o), 440);
        }
    }

    // From the first row down to the actions below the page.
    fn ware_rows(&mut self, o: Lower, first: f32, v: &crate::shop::Shop) {
        let columns = [(271., 293., 27), (135., 171., 27)];
        let start = if v.fitting { 41. } else { 21. };
        self.lower_paper(o, start, first, &columns[..1 + usize::from(v.fitting)]);
        let list = v.tag == "shop_list";
        for (i, item) in v.items.iter().enumerate().filter(|&(i, _)| i != v.row) {
            let top = first + 16. * i as f32;
            self.ware(o, top, item, v, Ware::Shelf);
            if list {
                self.hits
                    .push((o.at(4., top, 294., top + 16.), Intent::Move(v.start + i)));
            }
        }
        if let Some(item) = v.items.get(v.row) {
            let top = first + 16. * v.row as f32;
            let b = self.lower_raise(o, top - 4.);
            self.shop_shine(v, false);
            self.ware(o, top, item, v, Ware::Raised);
            if list {
                self.hits.push((b, Intent::Move(v.start + v.row)));
            }
        }
        self.lower_scroll(o, first, v);
        self.lower_help(o, &v.help);
        let (below, bare) = if v.fitting {
            key_shelf(self.viewport[1])
        } else {
            let [_, y, _, h] = o.at(0., 0., 320., 221.);
            (y + h + 5, false)
        };
        self.bare_keys = bare;
        if let Some(q) = v.quote {
            let hung = o.down(first - 44. + 16. * v.row as f32);
            self.popups.counted = Some((hung, q));
        }
        self.ware_count(o, below, v);
        if let Some(menu) = &v.menu {
            let [x, y, w, h] = o.at(0., 0., 320., 188.);
            // The rows drop in one after another.
            let level = self.popups.menu.level(true, popup::Popups::SORT) as f32;
            let last = menu.rows.len() as f32 - 1.;
            let hung = popup::Hung {
                menu: menu.clone(),
                at: [x + (w - 422) / 2, y + 60, 41],
                shade: [x, y, w, h],
            };
            let head = (y + 60 + 36) as f32;
            let shown = |y: f32| {
                let row = ((y - head) / 41.).floor().min(last);
                if row < 0. {
                    (level / 2.).min(1.)
                } else {
                    ((level - 2. * row) / 4.).clamp(0., 1.)
                }
            };
            self.rect(hung.shade, INK, (150. * (level / 4.).min(1.)) as u8);
            self.popup(hung.area(), 0., shown, |ui| ui.hung_menu(&hung));
            self.popups.hung = None;
        }
        let mut keys = v.keys.clone();
        if v.tag == "shop_quantity" && v.quote.is_some_and(|q| q.amount > 0) {
            if let Some(action) = keys.iter_mut().find(|a| a.0 == Pad::A && a.1 == "OK") {
                action.1 = if v.sale { "Sell" } else { "Buy" };
            }
        }
        // Lists of possessions also have keys for their neighbours. Let those
        // reach past the page on the right, not over the merchant.
        let right = x_end(o).max((o.x + self.keys_width(&keys)).min(1262));
        self.shop_keys(&keys, right, below);
        self.bare_keys = false;
    }

    // What the lower screen leaves out: the most that can change hands, and
    // the money it would leave.
    fn ware_total(&mut self, o: Lower, y: i32, q: crate::shop::Quote, sale: bool) {
        let x = o.x;
        // The page for possessions is narrow, and its keys need the rest.
        let [label_x, label_w, left_x] = if sale { [86, 82, 174] } else { [92, 140, 238] };
        if !self.bare_keys {
            self.rect([x, y, left_x + 92, 34], INK, 235);
        }
        self.iv_name(
            [x + 10, y + 6, 80, 22],
            0xf79600,
            &format!("Max {}", q.limit),
            0.,
        );
        let label = if sale { "After sale" } else { "After purchase" };
        self.iv_name([x + label_x, y + 6, label_w, 22], 0xf79600, label, 1.);
        let left = q.projected.to_string();
        self.iv_number([x + left_x, y + 5, 84, 24], PAPER, &left, 1.);
    }

    // The pages that L and R turn to.
    fn neighbours(&mut self, o: Lower, v: &crate::shop::Shop) {
        // The keys go while a number or an order is being chosen, but the
        // lower screen's labels stay.
        let pair = match v.title {
            "Head" => [109, 107],
            "Upper Body" => [106, 108],
            "Lower Body" => [107, 109],
            "Accessory" => [108, 106],
            "All Items" => [112, 110],
            "Weapon" => [111, 113],
            "Armor" => [110, 112],
            "Items" if v.sale => [113, 111],
            _ => [Pad::L, Pad::R].map(|key| {
                let label = v.keys.iter().find(|a| a.0 == key).map(|a| a.1);
                match label {
                    Some("Sword") => 103,
                    Some("Gun") => 104,
                    Some("Bullet") => 105,
                    _ => 0,
                }
            }),
        };
        for (index, badge, l, right) in [(pair[0], 101, 4., false), (pair[1], 102, 300., true)] {
            let (w, label) = match index {
                103 => (27., "SWORD"),
                104 => (16., "GUN"),
                105 => (32., "BULLET"),
                106 => (22., "HEAD"),
                107 => (22., "BODY"),
                108 => (16., "LEG"),
                109 => (38., "ACCESSORY"),
                110 => (32., "WEAPON"),
                111 => (32., "ALL ITEM"),
                112 => (32., "USE ITEM"),
                113 => (27., "ARMOR"),
                _ => continue,
            };
            let own = |w: f32| (w * o.tall).round() as i32;
            let [x, y, _, h] = o.at(l, 1., l + 16., 9.);
            let x = if right { x_end(o) - own(4. + 16.) } else { x };
            self.art
                .sprite(&mut self.canvas, "shop", 0, badge, [x, y, own(16.), h], 1.);
            let x = if right {
                x - own(w + 1.5)
            } else {
                x + own(18.)
            };
            let [_, y, _, h] = o.at(0., 2., 1., 9.);
            self.lower_caption([x, y, own(w), h], index, 0xf79600, label);
        }
    }

    fn ware(
        &mut self,
        o: Lower,
        top: f32,
        item: &crate::shop::Item,
        v: &crate::shop::Shop,
        place: Ware,
    ) {
        let active = place == Ware::Raised;
        let (plain, price, have) = match place {
            Ware::Worn => (0, 0, 0x7b4900),
            Ware::Shelf => (0x101010, 0x5a595a, 0x7b4900),
            Ware::Raised => (0xffffff, 0xffffff, 0xf79600),
        };
        // What cannot be bought or sold is dimmed.
        let barred = if v.sale {
            item.worn
        } else {
            item.price > v.money && !v.message()
        };
        let name = match place {
            Ware::Shelf if barred => 0x5a595a,
            Ware::Raised if barred => 0x737573,
            _ => plain,
        };
        // A flag lies over the icon, but under the first letter.
        if item.new && place != Ware::Worn {
            let rise = if active { 11. } else { 0. };
            self.lower_name(o, top, item.icon, "", name, if active { 11. } else { 0. });
            for (index, l, t, r, b, alpha) in [
                (141, 1., 2., 36., 13., 0.6),
                (142, 0., 1., 35., 12., 1.),
                (143, 2.5, 2.4, 31.5, 12.4, 1.),
            ] {
                let b = o.at(l, top + t - rise, r, top + b - rise);
                self.art
                    .sprite(&mut self.canvas, "shop", 0, index, b, alpha);
            }
            if active {
                self.lower_text(o, [24., top - 1., 135.], name, &item.name, 0., Strike::Text);
            } else {
                self.lower_text(
                    o,
                    [33.8, top + 2., 135.],
                    name,
                    &item.name,
                    0.,
                    Strike::Small,
                );
            }
        } else {
            let raised = if active { 11. } else { 0. };
            self.lower_name(o, top, item.icon, &item.name, name, raised);
        }
        if item.worn {
            let [x, y, _, h] = if active {
                o.at(7., top + 6., 13., top + 13.)
            } else {
                o.at(17., top + 8., 23., top + 15.)
            };
            let b = [x, y, h * 6 / 7, h];
            self.art
                .sprite(&mut self.canvas, "icon", 1, 0x8000 | 47, b, 1.);
        }
        let t = if active { top } else { top + 2. };
        let strike = Strike::Figures;
        let count = item.have.to_string();
        self.lower_text(o, [272., t, 289.5], have, &count, 1., strike);
        let worn = place == Ware::Worn;
        if let Some(n) = item.power.filter(|_| v.fitting) {
            let base = v.equipped.as_ref().and_then(|e| e.power);
            let tone = match n.cmp(&base.unwrap_or(n)) {
                std::cmp::Ordering::Equal => plain,
                _ if worn => plain,
                std::cmp::Ordering::Greater if active => 0x73df21,
                std::cmp::Ordering::Greater => 0x008200,
                std::cmp::Ordering::Less if active => 0xff4838,
                std::cmp::Ordering::Less => 0xde0c10,
            };
            self.lower_text(o, [136., t, 167.5], tone, &n.to_string(), 1., strike);
            if let Some(base) = base.filter(|_| !worn) {
                self.lower_text(o, [172., t, 203.], tone, &change(n, base), 1., strike);
            }
        }
        if worn {
            return;
        }
        if item.promotion && !v.sale {
            let [x, y, w, h] = o.mark(203., t + 1., 231., t + 10.);
            if self
                .art
                .sprite(&mut self.canvas, "shop", 0, 148, [x, y, w, h], 1.)
            {
                for (index, b) in [
                    (150, [x + 1, y + 1, w - 2, h - 2]),
                    (147, [x + 9, y + 3, w - 15, h - 6]),
                ] {
                    self.art.sprite(&mut self.canvas, "shop", 0, index, b, 1.);
                }
            } else {
                self.rect([x, y, w, h], 0xef1821, 255);
                self.iv_name([x, y, w, h], PAPER, "SALE", 0.5);
            }
        }
        let amount = item.price.to_string();
        self.lower_text(o, [232., t, 267.5], price, &amount, 1., strike);
    }

    // The number box comes in from the right, and leaves the same way.
    fn ware_count(&mut self, o: Lower, below: i32, v: &crate::shop::Shop) {
        const FULL: u32 = popup::Popups::NUMBER;
        let Some((hung, q)) = self.popups.counted else {
            return;
        };
        let open = v.quote.is_some();
        let live = v.tag == "shop_quantity";
        let first = self.hits.len();
        let level = self.popups.number.level(open, FULL);
        if level > 0 || open {
            let [x, y, w, h] = hung.at(190., 6., 320., 54.);
            let right = (1. - level as f32 / FULL as f32) * 127. * o.wide;
            self.popup(
                [x, y, w, h],
                right,
                |_| 1.,
                |ui| ui.ware_number(hung, q, live),
            );
        }
        let part = self.popups.total.level(live, FULL) as f32 / FULL as f32;
        if part > 0. {
            let below = below + if self.bare_keys { 3 } else { 0 };
            self.popup(
                [o.x, below, 330, 34],
                0.,
                |_| part,
                |ui| ui.ware_total(o, below, q, v.sale),
            );
        }
        if !open {
            self.hits.truncate(first);
        }
    }

    fn hung_menu(&mut self, hung: &popup::Hung) {
        let [x, y, step] = hung.at;
        self.shop_menu(&hung.menu, x, y, step, Look::Striped);
    }

    // The question leaves to the left once it is answered.
    fn leave_menu(&mut self) {
        let full = popup::Popups::PAGE;
        let level = self.popups.menu.level(false, full);
        let Some(hung) = self.popups.hung.take().filter(|_| level > 0) else {
            return;
        };
        let part = level as f32 / full as f32;
        let first = self.hits.len();
        self.still = Some(hung.menu.row);
        self.rect(hung.shade, INK, (104. * part) as u8);
        let [x, y, w, h] = hung.area();
        self.popup(
            [0, y, x + w, h],
            (part - 1.) * popup::TRAVEL,
            |_| part,
            |ui| ui.hung_menu(&hung),
        );
        self.still = None;
        self.hits.truncate(first);
        self.popups.hung = Some(hung);
    }

    // The number box hangs over the row it counts.
    fn ware_number(&mut self, o: Lower, q: crate::shop::Quote, editable: bool) {
        self.rect(o.at(194., 21., 308., 43.), 0, 130);
        self.rect(o.at(193., 20., 307., 42.), 0xf79600, 255);
        self.rect(o.at(194., 21., 306., 41.), 0, 255);
        self.lower_caption(o.mark(200., 25., 236., 38.), 192, 0xf79600, "Number");
        let tone = if q.amount < q.limit { PAPER } else { 0xf79600 };
        self.iv_number(o.at(240., 25., 289., 37.), tone, &q.amount.to_string(), 1.);
        for (index, t, key) in [(194, 15., Pad::UP), (195, 38., Pad::DOWN)] {
            let b = o.mark(276., t, 290., t + 9.);
            self.art.sprite(&mut self.canvas, "shop", 0, index, b, 1.);
            if editable {
                // Reach beyond the small arrow, up to the middle of the box.
                let b = if key == Pad::UP {
                    o.at(262., 9., 304., 31.)
                } else {
                    o.at(262., 31., 304., 53.)
                };
                self.hits.push((b, Intent::Key(key)));
            }
        }
    }

    // A shop's keys, with Back and OK.
    fn shop_keys(&mut self, keys: &[Action], right: i32, y: i32) {
        self.all_keys = true;
        self.actions_at(keys, right, y);
        self.all_keys = false;
    }

    pub(super) fn shop(&mut self, v: &crate::shop::Shop) {
        // Camp's Equip and the merchant's menu keep their own pages.
        if !v.equipment && v.tag != "shop_home" {
            return self.wares(v);
        }
        let fitting = v.fitting || v.equipment;
        let x = if fitting { 20 } else { 730 };
        let mut y = if fitting {
            crate::shop::FITTING_TOP
        } else {
            117
        };
        if v.tag == "shop_home" {
            if let Some(m) = &v.menu {
                let step = (216 / m.rows.len().max(1) as i32).min(48);
                // Its help hangs from the last row, as wide as the frame.
                let help = y + 48 + m.rows.len() as i32 * step;
                let area = [x + 20, y, 470, help - y + 80];
                self.enter_page(popup::Kind::Home, area, |ui| {
                    ui.shop_menu(m, x + 44, y + 8, step, Look::Striped);
                    ui.striped_help([x + 40, help, 430], &v.help);
                });
            }
            self.shop_keys(&v.keys, 1250, 451);
            return;
        }
        let message = v.message();
        let edit = v.quote.is_some() || message || v.tag == "shop_quantity";
        let sort = matches!(v.tag, "shop_sort" | "equipment_sort");
        let armor = v.equipment && v.items.first().is_some_and(|i| i.armor.is_some());
        let stat = match v.title {
            _ if armor => "HP",
            "Head" | "Upper Body" | "Lower Body" => "HP",
            "Accessory" => "MP",
            _ if v.items.iter().any(|i| i.power.is_some()) => "Power",
            _ => "",
        };
        let value = if armor {
            "MP"
        } else if v.equipment && v.items.iter().any(|i| i.gun_range.is_some()) {
            "Target Hits"
        } else if v.equipment {
            "Change"
        } else if v.sale {
            "Value"
        } else {
            "Price"
        };
        let cols = Columns::for_shop(v);
        let width = cols.width;
        let span = width + 22;
        let right = x + width;
        let summary = v.equipped.as_ref().filter(|_| !edit);
        self.rect([x, y, span, 28], 0, 255);
        if let Some(q) = v.quote {
            if message {
                self.iv_name([x + 6, y + 3, 118, 22], 0xffa400, "Quantity", 0.);
                self.iv_number(
                    [x + 126, y + 2, 92, 24],
                    PAPER,
                    &format!("{}/{}", q.amount, q.limit),
                    0.5,
                );
            } else {
                self.iv_name([x + 6, y + 3, 210, 22], 0xffa400, v.title, 0.);
            }
            let label = if v.sale {
                "After sale"
            } else {
                "After purchase"
            };
            self.iv_name([x + span - 302, y + 3, 170, 22], 0xffa400, label, 1.);
            self.iv_number(
                [x + span - 126, y + 2, 118, 24],
                PAPER,
                &q.projected.to_string(),
                1.,
            );
        } else {
            self.iv_name([x + 3, y + 3, span - 30, 22], 0xffa400, v.title, 0.5);
            if v.count > v.items.len() {
                self.iv_number(
                    [x + span - 135, y + 2, 130, 24],
                    0xffffff,
                    &format!("{}/{}", v.start + v.row + 1, v.count),
                    1.,
                );
            }
        }
        y += 28;
        if let Some(item) = summary {
            self.shop_line([x, y, width, 36], item, cols, false, v, true);
            for dy in 0..36 {
                self.rect([right, y + dy, 22, 1], 0, 255);
                self.rect([right, y + dy, 21 - dy / 2, 1], 0xff9c00, 255);
            }
            y += 36;
        }
        let stat_x = cols.stat_left(right);
        let stat = match (stat, v.title) {
            ("Power", "Gun" | "Bullet" | "Bullets") => "Base Power",
            _ => stat,
        };
        self.rect([x, y, span, 27], 0, 255);
        for (l, w, label) in [
            (x + 6, 115, "Name"),
            (stat_x, cols.stat, stat),
            (stat_x + cols.stat, cols.change, "Change"),
            (right - 69 - cols.value, cols.value, value),
            (right - 69, 69, "Have"),
        ] {
            if w == 0 {
                continue;
            }
            self.iv_name([l, y + 2, w, 22], 0xffaa00, label, 0.5);
        }
        y += 27;
        let bottom = if fitting { 606 } else { 426 };
        let len = if edit { 1 } else { v.items.len().max(1) as i32 };
        let step = if edit {
            40
        } else {
            ((bottom - y) / len).clamp(1, 39)
        };
        let base = y;
        let height = if edit { step } else { bottom - y };
        self.silver_paper([x - 6, base - 1, span + 12, height + 3]);
        if !edit {
            self.scroll_track(
                [right, base + 3, 22, height - 6],
                v.start,
                v.items.len(),
                v.count,
            );
        }
        for (n, item) in v.items.iter().enumerate() {
            if edit && n != v.row {
                continue;
            }
            let active = n == v.row && !sort && !message;
            let lift = if active { 10 } else { 0 };
            let b = [x - lift, y, width + lift, step];
            self.shop_line(b, item, cols, active, v, false);
            if matches!(v.tag, "shop_list" | "equipment") {
                self.hits.push((b, Intent::Move(n + v.start)));
            }
            y += step;
        }
        // Continue the column bands through unoccupied rows, without
        // extending the row targets or inventing empty records.
        while y < base + height {
            let h = step.min(base + height - y);
            if !stat.is_empty() {
                self.rect([stat_x, y, cols.stat, h], 0, 29);
            }
            self.rect([right - 69, y, 69, h], 0, 29);
            if h > 1 {
                self.rect([x, y + h - 1, width, 1], 0xffffff, 218);
                self.rect([x, y + h - 2, width, 1], 0x363636, 90);
            }
            y += h;
        }
        y = base + height;
        if let Some(quote) = v.quote.filter(|_| !message) {
            self.shop_quantity(x, y + 4, span, quote, v.tag == "shop_quantity");
            y += 68;
        }
        if let Some(menu) = &v.menu {
            let top = if sort { base + 4 } else { y + 8 };
            let step = if sort {
                41
            } else if fitting {
                42
            } else {
                49
            };
            self.rect([x - 14, base, span + 16, y - base], INK, 104);
            self.shop_menu(menu, x + (width - 410) / 2, top, step, Look::Glossy);
            y = top + 36 + step * menu.rows.len() as i32;
        }
        if !message {
            let help = if fitting {
                y.min(607) + 3
            } else {
                y.min(430) + 2
            };
            if !sort {
                self.shop_help(x - 6, help, span + 12, &v.help);
            }
            let action_y = if fitting {
                (help + 64).min(676)
            } else {
                (help + 64).min(491)
            };
            if v.tag == "shop_quantity" && v.quote.is_some_and(|q| q.amount > 0) {
                let mut keys = v.keys.clone();
                if let Some(action) = keys.iter_mut().find(|a| a.0 == Pad::A && a.1 == "OK") {
                    action.1 = if v.sale { "Sell" } else { "Buy" };
                }
                self.actions_at(&keys, x + span, action_y);
            } else {
                self.actions_at(&v.keys, x + span, action_y);
            }
        } else {
            self.actions_at(&v.keys, x + span, 440);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_sit_in_the_middle_of_the_bar() {
        // The console's own shape, and then a wide window.
        assert_eq!(key_shelf(768), (678, true));
        let (y, bare) = key_shelf(720);
        assert!(!bare && y >= crate::shop::FITTING_TOP + 409);
        assert!(key_shelf(960).0 + 40 <= 720);
    }

    #[test]
    fn the_list_fades_once_and_holds_between_steps() {
        let view = |tag| {
            View::Shop(crate::shop::Shop {
                tag,
                fitting: true,
                ..Default::default()
            })
        };
        let mut r = Reveal::default();
        // Nothing sampled yet, as in a still picture: the list is whole.
        assert_eq!(r.level(Page::List), Reveal::FULL);
        assert!(r.sample(&view("shop_open"), 100));
        assert_eq!((r.level(Page::List), r.whole), (0, true));
        for n in 1..=8 {
            assert!(r.sample(&view("shop_open"), 100 + n));
            assert_eq!(r.level(Page::List), n as u32);
        }
        for tag in ["shop_list", "shop_open", "shop_quantity", "shop_open"] {
            assert!(!r.sample(&view(tag), 110));
            assert_eq!(r.level(Page::List), Reveal::FULL);
        }
        assert!(r.sample(&view("shop_message"), 111));
        assert_eq!(r.level(Page::Row), Reveal::FULL);
        assert!(r.sample(&view("shop_buy"), 200));
        assert_eq!(r.level(Page::Row), 0);
        // The row stayed, so only the rest of the list comes back.
        assert!(r.sample(&view("shop_open"), 201));
        assert_eq!((r.level(Page::List), r.whole), (0, false));
        assert!(r.sample(&View::Hidden, 202));
        assert!(!r.sample(&View::Hidden, 203));
    }
}
