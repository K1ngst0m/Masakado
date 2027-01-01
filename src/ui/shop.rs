use super::{destinations::Look, ink::Strike, *};

pub(super) fn change(value: u32, equipped: u32) -> String {
    match i64::from(value) - i64::from(equipped) {
        0 => "0".into(),
        delta => format!("{delta:+}"),
    }
}

/// A lower-screen page on the main screen: where its corner lands, and how
/// far one of its pixels reaches each way.
#[derive(Clone, Copy)]
pub(super) struct Lower {
    pub x: i32,
    pub y: i32,
    pub wide: f32,
    pub tall: f32,
}

// Beside the merchant.
const COUNTER: Lower = Lower {
    x: 698,
    y: 115,
    wide: 1.7,
    tall: 1.7,
};
/// Where the black border along the foot of the picture begins. It is as
/// tall as a row of keys.
const BORDER: i32 = 657;
// Wider than tall, to line up with the stats above it. Its help ends where
// the border begins, and its keys are on that.
const WARES: Lower = Lower {
    x: 20,
    y: crate::shop::FITTING_TOP,
    wide: 2.09,
    tall: (BORDER - crate::shop::FITTING_TOP) as f32 / 221.,
};

impl Lower {
    fn at(self, l: f32, t: f32, r: f32, b: f32) -> Box2 {
        let [l, r] = [l, r].map(|v| self.x + (v * self.wide).round() as i32);
        let [t, b] = [t, b].map(|v| self.y + (v * self.tall).round() as i32);
        [l, t, r - l, b - t]
    }

    /// The same place, for a picture that has to keep its shape.
    pub fn mark(self, l: f32, t: f32, r: f32, b: f32) -> Box2 {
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
    // Ticks left until it begins to come in.
    wait: u32,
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
    /// A whole page takes as long as any other box.
    const WHOLE: u32 = popup::Popups::BOX;

    fn full(self) -> u32 {
        if self.whole {
            Self::WHOLE
        } else {
            Self::FULL
        }
    }

    /// Pass every guest display tick. True while there is a step to repaint.
    pub(super) fn sample(&mut self, view: &View, tick: u64) -> bool {
        let page = match view {
            View::Shop(v) => Page::of(v),
            _ => Page::Absent,
        };
        let most = self.full() + self.wait;
        let passed = tick.saturating_sub(self.tick).min(most.into()) as u32;
        self.tick = tick;
        if page != self.page {
            self.whole = self.page == Page::Absent;
            self.level = self.level.min(Self::FULL);
            // The menu before a list is still leaving.
            self.wait = match view {
                _ if !self.whole => 0,
                View::Shop(v) if v.tag == "shop_appraise" => 4,
                _ => 9,
            };
            if self.whole || page == Page::Absent {
                self.level = 0;
            }
            self.page = page;
            return true;
        }
        let old = self.level;
        self.level = match page {
            Page::List => {
                let waited = self.wait.min(passed);
                self.wait -= waited;
                (old + passed - waited).min(self.full())
            }
            _ => old.saturating_sub(passed),
        };
        old != self.level
    }

    fn level(self, page: Page) -> u32 {
        match page {
            _ if page == self.page => self.level,
            Page::List => self.full(),
            _ => 0,
        }
    }
}

fn x_end(o: Lower) -> i32 {
    let [x, _, w, _] = o.at(0., 0., 320., 1.);
    x + w
}

/// The light on the red edge of a raised row, which runs from right to left,
/// in pixels and ticks of the lower screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Glint {
    long: f32,
    start: f32,
    step: f32,
    cycle: u64,
}

impl Glint {
    const fn new(long: f32, start: f32, step: f32, cycle: u64) -> Self {
        Self {
            long,
            start,
            step,
            cycle,
        }
    }
    pub const LIST: Self = Self::new(290., 330., 4.5, 82);
    /// Two lists side by side.
    pub const COLUMN: Self = Self::new(156., 330., 4.5, 82);
    pub const SORT: Self = Self::new(132., 161., 2.32, 82);
    /// The lists over the cards in a battle.
    pub const BATTLE: Self = Self::new(156., 190., 2.9, 82);
    /// The shops take longer.
    pub const SHOP: Self = Self::new(290., 330., 2.9, 128);

    /// How much of the screen one of those pixels takes on an edge this long.
    pub fn scale(self, w: i32) -> f32 {
        w as f32 / self.long
    }

    /// Where the middle of the light is.
    fn at(self, tick: u64) -> f32 {
        self.start - self.step * (tick % self.cycle) as f32
    }
}

/// How strong it is this many of those pixels off its middle.
fn glow(far: f32) -> f32 {
    let far = (far.abs() / 29.).min(1.);
    (1. - far + ((far * std::f32::consts::PI).cos() + 1.) / 2.) / 2.
}

#[test]
fn the_light_is_that_of_the_lower_screen() {
    for g in [
        Glint::LIST,
        Glint::COLUMN,
        Glint::SORT,
        Glint::BATTLE,
        Glint::SHOP,
    ] {
        // It has left the row when it starts over.
        assert!(g.at(0) - 29. >= g.long);
        assert!(g.at(g.cycle - 1) <= -26.);
        assert_eq!(g.at(g.cycle), g.at(0));
    }
    // As recorded there.
    for (far, seen) in [
        (0., 255.),
        (3., 239.),
        (7., 207.),
        (14., 134.),
        (21., 56.),
        (26., 16.),
    ] {
        assert!((glow(far) * 255. - seen).abs() < 3., "{far}");
    }
    assert_eq!((glow(29.), glow(-40.)), (0., 0.));
}

impl Ui {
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
    // The game's captions are pictures of English words.
    pub(super) fn lower_caption(&mut self, b: Box2, index: u16, tone: u32, label: &str) {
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
        self.page_keys([x, y + h, w], &v.keys);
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

    // The red edge of a raised row, with the light that runs along it from
    // right to left. `wide` is how much a pixel of the lower screen takes.
    pub(super) fn shine(&mut self, [x, y, w, h]: Box2, wide: f32, glint: Glint) {
        let center = glint.at(self.tick);
        self.rect([x, y, w, h], 0xcd0000, 255);
        for dx in 0..w {
            let light = (glow(dx as f32 / wide - center) * 255.).round() as u8;
            if light > 0 {
                self.rect([x + dx, y, 1, h], 0xffffff, light);
            }
        }
    }

    pub(super) fn shop_shine(&mut self, v: &crate::shop::Shop, alone: bool) {
        let Some((o, top)) = raised(v) else { return };
        let [x, y, w, h] = o.at(4., top + 19., 294., top + 21.);
        self.shine([x, y, w, h], o.wide, Glint::SHOP);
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
        let whole = self.reveal.whole;
        let part = if whole {
            level as f32 / Reveal::WHOLE as f32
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
            let full = popup::Popups::BOX;
            let part = self.popups.menu.level(true, full) as f32 / full as f32;
            self.rect(hung.shade, INK, (104. * part) as u8);
            let first = self.hits.len();
            self.slide_in(hung.area(), part, |ui| ui.hung_menu(&hung));
            if v.keys.is_empty() {
                self.hits.truncate(first);
            }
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
        // No row is raised behind the box that sorts them.
        let up = (v.tag != "shop_sort").then_some(v.row);
        for (i, item) in v.items.iter().enumerate().filter(|&(i, _)| Some(i) != up) {
            let top = first + 16. * i as f32;
            self.ware(o, top, item, v, Ware::Shelf);
            if list {
                self.hits
                    .push((o.at(4., top, 294., top + 16.), Intent::Move(v.start + i)));
            }
        }
        if let Some(item) = up.and_then(|row| v.items.get(row)) {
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
        let [x, y, w, h] = o.at(0., 0., 320., 221.);
        let mut keys = v.keys.clone();
        if v.tag == "shop_quantity" && v.quote.is_some_and(|q| q.amount > 0) {
            if let Some(action) = keys.iter_mut().find(|a| a.0 == Pad::A && a.1 == "OK") {
                action.1 = if v.sale { "Sell" } else { "Buy" };
            }
        }
        if v.tag == "shop_quantity" && v.quote.is_some() {
            self.keys_under = o.x + Self::total_columns(v.sale)[2] + 92;
        }
        if v.fitting {
            self.border_keys([x, y + h, w], &keys, Slots::All);
        } else {
            self.page_keys([x, y + h, w], &keys);
        }
        self.keys_under = 0;
        if let Some(q) = v.quote {
            let hung = o.down(first - 44. + 16. * v.row as f32);
            self.popups.counted = Some((hung, q));
        }
        self.ware_count(o, y + h + if v.fitting { 4 } else { 6 }, v);
        if let Some(menu) = &v.menu {
            let [x, y, w, h] = o.at(0., 0., 320., 188.);
            let [_, head, wide, step] = o.at(97., 26., 223., 42.);
            let rows: Vec<&str> = menu.rows.iter().map(String::as_str).collect();
            let at = [x + w / 2, head, wide, step];
            self.sort_box([x, y, w, h], at, &rows, menu.row, true);
            self.popups.hung = None;
        }
    }

    // What the lower screen leaves out: the most that can change hands, and
    // the money it would leave.
    /// Where the label of the total is, its width, and where the sum is.
    fn total_columns(sale: bool) -> [i32; 3] {
        // The page for possessions is narrow, and its keys need the rest.
        if sale {
            [86, 82, 174]
        } else {
            [92, 140, 238]
        }
    }

    fn ware_total(&mut self, o: Lower, y: i32, q: crate::shop::Quote, sale: bool) {
        let x = o.x;
        let [label_x, label_w, left_x] = Self::total_columns(sale);
        self.rect([x, y, left_x + 92, 34], INK, 235);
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
        self.lower_tabs(o, pair);
    }

    pub(super) fn lower_tabs(&mut self, o: Lower, pair: [u16; 2]) {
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
        if v.equipment {
            return self.gear(v);
        }
        if v.tag != "shop_home" {
            return self.wares(v);
        }
        let (x, y) = (730, 117);
        if let Some(m) = &v.menu {
            let step = (216 / m.rows.len().max(1) as i32).min(48);
            // Its help hangs from the last row, as wide as the frame.
            let help = y + 48 + m.rows.len() as i32 * step;
            let area = [x + 20, y, 470, help - y + 80];
            let first = self.hits.len();
            self.enter_page(popup::Kind::Home, area, |ui| {
                ui.shop_menu(m, x + 44, y + 8, step, Look::Striped);
                ui.striped_help([x + 40, help, 430], &v.help);
            });
            // Nothing takes a click before its keys are there.
            if v.keys.is_empty() {
                self.hits.truncate(first);
            }
        }
        self.shop_keys(&v.keys, 1250, 451);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goods(tag: &'static str, row: usize, sort: Option<usize>) -> crate::shop::Shop {
        let item = |name: &str| {
            let mut item = crate::shop::Item::default();
            item.name = name.into();
            item.price = 800;
            item.power = Some(67);
            item
        };
        let rows = [
            "New Product",
            "Price",
            "Alphabetic",
            "Item Type",
            "On Hand",
            "Effect",
        ];
        crate::shop::Shop {
            tag,
            title: "Sword",
            fitting: true,
            row,
            items: ["Sharp Sword", "Dies Irae", "Cursed Lance"]
                .map(item)
                .to_vec(),
            count: 3,
            equipped: Some(item("Samurai Sword")),
            keys: vec![
                Action(Pad::X, "Sort"),
                Action(Pad::B, "Back"),
                Action(Pad::A, "OK"),
            ],
            menu: sort.map(|row| crate::shop::Menu {
                caption: "Sort",
                row,
                rows: rows.map(String::from).to_vec(),
            }),
            ..Default::default()
        }
    }

    #[test]
    fn the_fitting_list_ends_at_the_border_and_only_keys_are_on_it() {
        for zoom in [1., 1.5, 2.] {
            let mut ui = Ui::new(None, 16. / 9.).unwrap();
            ui.density(zoom);
            for (tag, sort) in [("shop_list", None), ("shop_sort", Some(2))] {
                ui.hints_changed = true;
                ui.update(&View::Shop(goods(tag, 1, sort)), 1, None);
                let at = |x: f32, y: f32| {
                    let p = ui.canvas.pixel((x * zoom) as u32, (y * zoom) as u32);
                    p.unwrap().alpha()
                };
                assert_eq!(at(24., 656.), 255);
                // Between the last row of the help and the keys, and below.
                for x in [24., 200., 500., 680.] {
                    assert_eq!(at(x, 657.4), 0, "{zoom} {x}");
                    assert_eq!(at(x, 700.), 0);
                    assert_eq!(at(x, 719.5), 0);
                }
                let keys = ui.hits.iter().filter(|h| matches!(h.1, Intent::Key(_)));
                let keys: Vec<_> = keys.map(|h| h.0).filter(|b| b[3] == 40).collect();
                assert_eq!(keys.len(), 3);
                assert!(keys.iter().all(|b| b[1] == 658));
            }
        }
    }

    #[test]
    fn only_the_chosen_row_of_the_shops_sort_is_raised() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        for (row, sort) in [(0, 0), (1, 0), (2, 0), (1, 3), (1, 5)] {
            ui.update(
                &View::Shop(goods("shop_sort", row, Some(sort))),
                1 + sort as u64,
                None,
            );
            for i in 0..6 {
                let y = 350 + 29 * i as i32;
                let tone = |x: u32| ui.canvas.pixel(x, y as u32).unwrap().red();
                let (beside, inside) = (tone(218), tone(228));
                if i == sort {
                    assert_eq!([beside, inside], [0; 2]);
                } else {
                    assert!(
                        beside < 160 && inside > 200,
                        "{row} {sort} {i} {beside} {inside}"
                    );
                }
                let hit = ui.hit((300. / 1280., y as f32 / 720.), false);
                assert_eq!(hit, Some(Intent::Move(i)));
            }
        }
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
        // The menu before it is gone first.
        for n in 1..=9 {
            assert!(!r.sample(&view("shop_open"), 100 + n));
        }
        for n in 1..=16 {
            assert!(r.sample(&view("shop_open"), 109 + n));
            assert_eq!(r.level(Page::List), n as u32);
        }
        for tag in ["shop_list", "shop_open", "shop_quantity", "shop_open"] {
            assert!(!r.sample(&view(tag), 130));
            assert_eq!(r.level(Page::List), Reveal::WHOLE);
        }
        assert!(r.sample(&view("shop_message"), 131));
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
