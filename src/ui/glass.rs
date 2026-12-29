//! The look of the lower screen's pages: light see-through paper on a gray
//! backdrop, where lines and dots move between the two.
//! A page paints on nothing. `lay_page` puts the backdrop under it at the end,
//! and notes how much of that each spot lets through.
use super::*;

/// How much of the lines and dots shows at each spot of a page: opaque grays.
#[derive(Default)]
pub struct Openings {
    pub pixels: Vec<u8>,
    pub size: [u32; 2],
    pub revision: u64,
    /// Whether the page on show has any.
    live: bool,
}

/// All of the canvas.
pub(super) const PAGE: Box2 = [0, 0, 1280, 720];
/// The sheet beside a portrait.
pub(super) const SHEET: Box2 = [0, 216, 520, 504];

impl Ui {
    /// The backdrop is to show through this part of the canvas.
    pub(super) fn page(&mut self, area: Box2) {
        self.bare = Some(area);
    }

    pub(super) fn lay_page(&mut self) {
        let Some(area) = self.bare.take() else {
            return;
        };
        let zoom = self.canvas.zoom;
        let (wide, tall) = (self.panel.plain.width(), self.panel.plain.height());
        let margin = [(wide - 1280) / 2, (tall - 720) / 2];
        let [mx, my] = margin.map(|m| (m as f32 * zoom).round() as u32);
        let (cw, ch) = (self.canvas.width(), self.canvas.height());
        let size = (cw + 2 * mx, ch + 2 * my);
        if (self.panel.sized.width(), self.panel.sized.height()) != size {
            let mut bg = Pixmap::new(size.0, size.1).unwrap();
            bg.fill(tiny_skia::Color::from_rgba8(9, 13, 15, 255));
            let all = [0, 0, size.0 as i32, size.1 as i32];
            self.art.sprite(&mut bg, "commonbg", 0, 0, all, 1.);
            self.panel.sized = bg;
        }
        let part = self.damage.is_some();
        let [x, y, w, h] = area;
        let beside = x == 0 && w < 1280 && y + h == 720;
        self.foot = beside.then_some(w);
        self.note_openings(area, margin, part);
        let [x, y, w, h] = place(area, zoom).map(|v| v as usize);
        let (cw, pitch) = (cw as usize, size.0 as usize);
        let under = self.panel.sized.data().as_chunks::<4>().0;
        let page = self.canvas.pixels.data_mut().as_chunks_mut::<4>().0;
        // Two channels to a multiplication, on every core: this is most of
        // the work of a page as large as the window.
        const LO: u32 = 0x00ff00ff;
        let rows = &mut page[y * cw..(y + h) * cw];
        let band = h.div_ceil(4).max(1);
        std::thread::scope(|threads| {
            for (i, rows) in rows.chunks_mut(band * cw).enumerate() {
                threads.spawn(move || {
                    for (j, row) in rows.chunks_exact_mut(cw).enumerate() {
                        let line = y + i * band + j + my as usize;
                        let from = &under[line * pitch + mx as usize + x..][..w];
                        for (over, under) in row[x..][..w].iter_mut().zip(from) {
                            let o = u32::from_le_bytes(*over);
                            let u = u32::from_le_bytes(*under);
                            let rest = 255 - (o >> 24);
                            let rb = ((u & LO) * rest + LO) >> 8 & LO;
                            let ga = (((u >> 8) & LO) * rest + LO) & !LO;
                            *over = o.wrapping_add(rb | ga).to_le_bytes();
                        }
                    }
                });
            }
        });
    }

    fn note_openings(&mut self, area: Box2, [mx, my]: [u32; 2], part: bool) {
        let size = [1280 + 2 * mx, 720 + 2 * my];
        let open = &mut self.openings;
        open.live = true;
        open.revision += 1;
        if open.size != size || !part {
            open.size = size;
            // The margins are bare around a whole page.
            let gray = if area == PAGE { 255 } else { 0 };
            open.pixels.clear();
            open.pixels.resize((size[0] * size[1] * 4) as usize, gray);
            open.pixels
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|p| p[3] = 255);
        }
        let zoom = self.canvas.zoom;
        let (cw, ch) = (self.canvas.width() as usize, self.canvas.height() as usize);
        let page = self.canvas.pixels.data().as_chunks::<4>().0;
        let notes = open.pixels.as_chunks_mut::<4>().0;
        let at = |v: usize, end: usize| (((v as f32 + 0.5) * zoom) as usize).min(end - 1);
        let [x, y, w, h] = area.map(|v| v as usize);
        for row in y..y + h {
            let from = &page[at(row, ch) * cw..][..cw];
            let to = (row + my as usize) * size[0] as usize + mx as usize + x;
            for (i, note) in notes[to..][..w].iter_mut().enumerate() {
                note[..3].fill(255 - from[at(x + i, cw)][3]);
            }
        }
        // The backdrop alone goes on below a sheet.
        if let Some(wide) = self.foot {
            let from = (720 + my as usize) * size[0] as usize;
            for row in notes[from..].chunks_exact_mut(size[0] as usize) {
                for note in &mut row[mx as usize..][..wide as usize] {
                    note[..3].fill(255);
                }
            }
        }
    }

    /// Keep the lines and dots from what has just been painted there.
    pub(super) fn shut_openings(&mut self, path: &tiny_skia::Path, part: f32) {
        let open = &mut self.openings;
        let [w, h] = open.size;
        let Some(mut mask) = tiny_skia::Mask::new(w, h).filter(|_| open.live) else {
            return;
        };
        let at = Transform::from_translate((w - 1280) as f32 / 2., (h - 720) as f32 / 2.);
        mask.fill_path(path, tiny_skia::FillRule::Winding, false, at);
        for (note, &on) in open
            .pixels
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(mask.data())
        {
            if on != 0 {
                let left = (f32::from(note[0]) * (1. - part)) as u8;
                note[..3].fill(left);
            }
        }
        open.revision += 1;
    }

    pub(super) fn drop_openings(&mut self) {
        self.openings.live = false;
        self.bare = None;
    }

    /// Where the lines and dots show on this page, if they do.
    pub fn openings(&self) -> Option<&Openings> {
        Some(&self.openings).filter(|open| open.live)
    }

    /// Those lines and dots, on the page with its margins.
    pub fn page_effects(&self) -> Vec<([f32; 4], u8)> {
        self.crt.across(self.openings.size, self.tick)
    }

    pub(super) fn glass(&mut self, area: Box2) {
        self.rect(area, 0xf8f6f8, 216);
    }

    /// The line below each row of a list.
    pub(super) fn rules(&mut self, [x, y, w]: [i32; 3], step: i32, rows: i32) {
        for i in 1..=rows {
            self.rect([x, y + i * step - 2, w, 2], 0xffffff, 255);
            self.rect([x, y + i * step, w, 2], 0x9a989a, 230);
        }
    }

    /// The box a line of help is in, with its fine stripes.
    pub(super) fn help_box(&mut self, b @ [x, y, w, _]: Box2) {
        self.help_paper(b);
        self.rect([x, y, w, 3], 0x262626, 235);
    }

    /// The same without the line above it.
    pub(super) fn help_paper(&mut self, [x, y, w, h]: Box2) {
        self.rect([x, y, w, h], 0xf1eff1, 206);
        for i in 0..(h - 6) / 4 {
            self.rect([x, y + 4 + 4 * i, w, 2], 0xffffff, 74);
        }
        self.rect([x, y + h - 3, w, 3], 0x262626, 235);
    }

    /// The black bar behind the chosen row, in the white glow around it. Its
    /// red edge has a black line below.
    pub(super) fn raised_bar(&mut self, [x, y, w, h]: Box2) {
        for ring in (1..=6).rev() {
            self.rect(
                [x - ring, y - ring, w + 2 * ring, h + 2 * ring],
                0xffffff,
                60,
            );
        }
        self.rect([x, y, w, h], 0, 255);
    }

    /// The same with its light, which moves on while the page is still.
    pub(super) fn lit_bar(&mut self, area @ [x, y, w, h]: Box2) {
        self.raised_bar(area);
        self.light([x, y + h - 7, w, 5]);
    }

    pub(super) fn light(&mut self, area: Box2) {
        self.edge = Some(area);
        self.shine(area, area[2] as f32 / 290.);
    }

    /// Move the light along while the rest stays as it is.
    pub(super) fn step_light(&mut self) {
        let Some(area) = self.edge else { return };
        self.light(area);
        let [x, y, w, h] = place(area, self.canvas.zoom);
        self.damage = Some([[x, y, x + w, y + h].map(|v| v.max(0) as u32)]);
        self.revision += 1;
    }

    /// A plate with its corners cut.
    pub(super) fn cut(&mut self, [x, y, w, h]: Box2, color: u32, by: i32) {
        for i in 0..by {
            for y in [y + i, y + h - 1 - i] {
                self.rect([x + by - i, y, w - 2 * (by - i), 1], color, 255);
            }
        }
        self.rect([x, y + by, w, h - 2 * by], color, 255);
    }

    /// The icon of a row, in a white frame on the raised one.
    pub(super) fn tile(&mut self, icon: u16, [x, mid, size]: [i32; 3], on: bool) {
        let area = [x, mid - size / 2, size, size];
        let around = |by: i32| [x - by, mid - size / 2 - by, size + 2 * by, size + 2 * by];
        if on {
            self.cut(around(4), 0xffffff, 5);
            self.cut(around(1), 0, 4);
        } else {
            self.cut(area, 0, 3);
        }
        self.art.sprite(&mut self.canvas, "icon", 1, icon, area, 1.);
    }

    /// The same in one tone, as the game marks what is over and done with.
    pub(super) fn toned_tile(&mut self, icon: u16, [x, mid, size]: [i32; 3], on: bool, tone: u32) {
        let area = [x, mid - size / 2, size, size];
        let around = |by: i32| [x - by, mid - size / 2 - by, size + 2 * by, size + 2 * by];
        if on {
            self.cut(around(4), tone, 5);
            self.cut(around(1), 0, 4);
        } else {
            self.cut(area, 0, 3);
        }
        self.toned("icon", 1, icon, area, tone);
    }

    /// A picture with its white in this tone.
    pub(super) fn toned(&mut self, bank: &str, group: u16, index: u16, area: Box2, tone: u32) {
        let [_, r, g, b] = tone.to_be_bytes();
        if let Some(picture) = self.art.layer(bank, group, index).cloned() {
            let picture = crate::iv_art::tint(picture, [r, g, b]);
            crate::iv_art::blit(&mut self.canvas, &picture, area, 1.);
        }
    }

    /// The dark plate a number is on. The raised row is dark already.
    pub(super) fn number_plate(&mut self, [x, y, w, h]: Box2, on: bool) {
        if !on {
            self.rect([x + 3, y + 3, w, h], 0x858585, 255);
            self.rect([x, y, w, h], 0x373737, 255);
        }
    }

    /// A skill or a piece of equipment on the sheet beside a portrait.
    pub(super) fn sheet_row(
        &mut self,
        entry: &crate::battle::Entry,
        [x, y, w, h]: Box2,
        on: bool,
        color: u32,
    ) {
        // The red edge takes some of the bar's foot.
        let mid = y + h / 2 - if on { 3 } else { 0 };
        // The frame ends where the light begins.
        let size = if on {
            28.min(2 * (y + h - 11 - mid))
        } else {
            26
        };
        if let Some(icon) = entry.icon {
            self.tile(icon, [x + 9, mid, size], on);
        }
        self.skill_rank(x + 42, mid, entry.rank);
        let right = x + w - 6;
        let cost = entry.detail.strip_suffix(" MP");
        let room = if entry.detail.is_empty() { 8 } else { 86 };
        let left = x + 44;
        let height = if on { 30 } else { 26 };
        self.iv_text(
            [left, mid - height / 2, right - room - left, height],
            color,
            &entry.name,
            0.,
        );
        let ink = if on { 0xffffff } else { 0 };
        if let Some(cost) = cost {
            self.number_plate([right - 74, mid - 13, 71, 25], on);
            self.iv_number([right - 72, mid - 11, 42, 22], 0xffffff, cost, 1.);
            self.iv_name([right - 28, mid - 3, 24, 14], 0x8fe82a, "MP", 0.);
        } else if !entry.detail.is_empty() {
            self.iv_name([right - 74, mid - 11, 70, 22], ink, &entry.detail, 1.);
        }
    }

    /// Paint keys with Back and OK among them, as on the lower screen.
    pub(super) fn every_key(&mut self, keys: &[Action], right: i32, y: i32) {
        self.all_keys = true;
        self.actions_at(keys, right, y);
        self.all_keys = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log() -> View {
        View::PlayLog(crate::play_log::PlayLog {
            escort: None,
            first: 0,
            count: 12,
            lines: vec![("Time".into(), "0H 5M".into()); 5],
            keys: Vec::new(),
        })
    }

    #[test]
    fn effects_show_beside_and_through_the_paper_but_not_through_ink() {
        for zoom in [1., 1.5, 1.875] {
            let mut ui = Ui::new(None, 5. / 3.).unwrap();
            ui.density(zoom);
            ui.update(&log(), 1, None);
            let open = ui.openings().unwrap();
            assert_eq!(open.size, [1280, 768]);
            // The page starts 24 lines down, below the margin.
            let at = |x: usize, y: usize| open.pixels[((y + 24) * 1280 + x) * 4];
            assert_eq!(open.pixels[0], 255);
            assert_eq!(at(20, 300), 255);
            assert_eq!(at(600, 30), 0, "the title's bar");
            assert_eq!(at(600, 90), 0, "a label's bar");
            assert!((20..60).contains(&at(300, 160)), "the paper");
            // What is painted still covers the scene.
            assert!(ui.layer().pixels().iter().all(|p| p.alpha() == 255));
            // The town has none.
            ui.update(&View::Hidden, 2, None);
            assert!(ui.openings().is_none());
        }
    }

    #[test]
    fn effects_stay_on_the_page_and_move() {
        let mut ui = Ui::new(None, 5. / 3.).unwrap();
        ui.update(&log(), 1, None);
        let before = ui.page_effects();
        for tick in (2..4000).step_by(37) {
            ui.update(&log(), tick, None);
            for ([x, y, w, h], alpha) in ui.page_effects() {
                assert!(x > -20. && y > -20. && x + w < 1300. && y + h < 788.);
                assert!(alpha > 0);
            }
        }
        assert!(before != ui.page_effects());
    }
}
