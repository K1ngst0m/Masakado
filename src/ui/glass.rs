//! The look of the lower screen's pages: light see-through paper on a gray
//! backdrop, where lines and dots move between the two.
//! A page paints on nothing. `lay_page` puts the backdrop under it at the end,
//! and notes how much of that each spot lets through.
use super::{shop::Glint, *};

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
/// Top and height of the game's black band along the foot of its pages. It is
/// like the one with the name, and has the keys on it.
pub(crate) const BAND: [i32; 2] = [657, 42];
/// The same with the clear rows its picture ends in.
pub(crate) const BAND_PICTURE: i32 = 48;
/// Where the list beside a portrait ends, and the box of help begins.
pub(super) const FOOT: i32 = 597;

/// How large a pixel of the lower screen is in a list with rows this high.
fn column_unit(h: i32) -> f32 {
    h as f32 / 16.
}

/// Where a row of such a list has its icon, and what a skill costs.
pub(super) fn column_icon([x, y, _, h]: Box2) -> Box2 {
    let size = (12. * column_unit(h)).round() as i32;
    [x + 14, y + h / 2 - size / 2, size, size]
}
pub(super) fn column_plate([x, y, w, h]: Box2) -> Box2 {
    close_plate([x + w - 14, y + h / 2], column_unit(h), CLOSE)
}
/// How wide the plate of a cost is, and in a narrow list.
pub(super) const PLATE: f32 = 28.;
const CLOSE: f32 = 25.;

fn close_plate([right, mid]: [i32; 2], u: f32, wide: f32) -> Box2 {
    let [wide, tall] = [wide, 9.].map(|v: f32| (v * u).round() as i32);
    [right - wide, mid - tall / 2, wide, tall]
}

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

    /// Make what is painted there darker, but not the scene behind it.
    pub(super) fn darken(&mut self, area: Box2, by: u8) {
        let mut paint = Paint {
            blend_mode: tiny_skia::BlendMode::SourceAtop,
            ..Paint::default()
        };
        paint.set_color_rgba8(0, 0, 0, by);
        let [x, y, w, h] = place(area, self.canvas.zoom).map(|v| v as f32);
        let area = Rect::from_xywh(x, y, w, h).unwrap();
        self.canvas
            .fill_rect(area, &paint, Transform::identity(), None);
    }

    /// A page beside a portrait is on the scene itself, and has no backdrop.
    pub(super) fn sheet_page(&mut self) {
        self.bare = None;
        self.foot = Some(0);
    }

    /// The black plate with the name of a list beside a portrait. It comes
    /// from the edge of the screen and is cut like those of the stats.
    pub(super) fn sheet_head(&mut self) {
        for i in 0..31 {
            self.rect([0, 216 + i, 520 - (i - 20).max(0), 1], 0, 255);
        }
    }

    /// The light paper below it, down to there.
    pub(super) fn sheet_paper(&mut self, end: i32) {
        self.glass([0, 247, 520, end - 247]);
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
        self.lined_paper([x, y, w, h], (h - 6) / 4);
        self.rect([x, y + h - 3, w, 3], 0x262626, 235);
    }

    fn lined_paper(&mut self, area @ [x, y, w, _]: Box2, lines: i32) {
        self.rect(area, 0xf1eff1, 206);
        for i in 0..lines {
            self.rect([x, y + 4 + 4 * i, w, 2], 0xffffff, 74);
        }
    }

    /// The box of help on the scene. It ends at the band, whose black is all
    /// there is below it.
    pub(super) fn band_paper(&mut self, wide: i32) {
        let tall = BAND[0] - FOOT;
        self.lined_paper([0, FOOT, wide, tall], (tall - 2) / 4);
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
    pub(super) fn lit_bar(&mut self, area: Box2) {
        self.edged_bar(area, Glint::LIST);
    }

    pub(super) fn edged_bar(&mut self, area @ [x, y, w, h]: Box2, glint: Glint) {
        self.raised_bar(area);
        self.lit_edge([x, y + h - 7, w, 5], glint);
    }

    pub(super) fn lit_edge(&mut self, area: Box2, glint: Glint) {
        self.edge = Some((area, glint));
        self.shine(area, glint.scale(area[2]), glint);
    }

    /// Move the light along while the rest stays as it is.
    pub(super) fn step_light(&mut self) {
        self.step_light_since(self.revision);
    }

    /// The same, with whatever else changed since that revision.
    pub(super) fn step_light_since(&mut self, since: u64) {
        let Some((area, glint)) = self.edge else {
            return;
        };
        self.lit_edge(area, glint);
        self.patched(area, since);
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
        let edge = (size + 11) / 12;
        if on {
            self.cut(around(edge), 0xffffff, edge + 2);
        }
        self.cut(area, 0, edge);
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

    /// What a skill costs as on a sheet with one list: figures on a dark plate,
    /// and the tag with its black rim over the end of that. `right` is where
    /// the tag ends, `wide` how much of the plate there is, and `u` how large
    /// a pixel of the lower screen is.
    pub(super) fn sheet_cost(
        &mut self,
        [right, mid, wide]: [i32; 3],
        u: f32,
        cost: &str,
        on: bool,
    ) {
        let px = |v: f32| (v * u).round() as i32;
        let (top, tag) = (mid - px(6.), right - px(12.));
        let left = right - px(4.) - wide;
        if !on {
            let shade = px(1.).max(1);
            self.rect([left + shade, top + shade, wide, px(12.)], 0x777577, 255);
            self.rect([left, top, wide, px(12.)], 0x373737, 255);
        }
        self.iv_number([left, top, tag - left, px(12.)], 0xffffff, cost, 1.);
        self.mp_tag([tag, top + px(12.) - px(7.)], u);
    }

    /// The same as in a battle and where two lists are side by side: narrow
    /// figures close to the tag, on black.
    pub(super) fn close_cost(&mut self, at: [i32; 2], [u, wide]: [f32; 2], cost: &str, on: bool) {
        let px = |v: f32| (v * u).round() as i32;
        let [left, top, wide, tall] = close_plate(at, u, wide);
        let right = left + wide;
        if !on {
            let shade = px(1.).max(1);
            self.rect([left + shade, top + shade, wide, tall], 0x6a686a, 255);
            self.rect([left, top, wide, tall], 0, 255);
        }
        let tag = right - px(12.);
        let bottom = top + tall;
        let figures = cost.bytes().all(|c| c.is_ascii_digit());
        let drawn = figures
            && cost.bytes().rev().enumerate().all(|(i, digit)| {
                let x = tag - px(4. + 4. * i as f32);
                let area = [x, bottom - px(9.), px(5.), px(10.)];
                let index = 36 + u16::from(digit - b'0');
                self.art
                    .sprite(&mut self.canvas, "NUMBERFONT", 1, index, area, 1.)
            });
        if !drawn {
            self.iv_number([left, top, tag - left, tall], 0xffffff, cost, 1.);
        }
        self.mp_tag([tag, bottom - px(7.)], u);
    }

    fn mp_tag(&mut self, [x, y]: [i32; 2], u: f32) {
        let area = [x, y, (12. * u).round() as i32, (7. * u).round() as i32];
        if !self
            .art
            .sprite(&mut self.canvas, "battlelow", 0, 7, area, 1.)
        {
            self.iv_name(area, 0x6bba29, "MP", 0.5);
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
        // A row of the lower screen has 16 lines, and the icon 12 of them.
        let u = (if on { h - 8 } else { h } as f32 / 16.).min(2.4);
        let size = (12. * u).round() as i32;
        if let Some(icon) = entry.icon {
            self.tile(icon, [x + 9, mid, size], on);
        }
        self.skill_rank(x + 13 + size, mid, entry.rank);
        let right = x + w - 6;
        let cost = entry.detail.strip_suffix(" MP");
        // The tag moves on a little with the raised row.
        let tag = right - if on { 0 } else { (2. * u).round() as i32 };
        let plate = ((37. * u) as i32).min(w / 4);
        let room = match cost {
            Some(_) => plate + (6. * u) as i32 + 6,
            None if entry.detail.is_empty() => 8,
            None => 86,
        };
        let left = x + 9 + size + (2.5 * u) as i32;
        let height = if on { 30 } else { 26 };
        self.iv_text(
            [left, mid - height / 2, right - room - left, height],
            color,
            &entry.name,
            0.,
        );
        let ink = if on { 0xffffff } else { 0 };
        if let Some(cost) = cost {
            self.sheet_cost([tag, mid, plate], u, cost, on);
        } else if !entry.detail.is_empty() {
            self.iv_name([right - 74, mid - 11, 70, 22], ink, &entry.detail, 1.);
        }
    }

    /// One row of a narrow list. The chosen one is higher than the others and
    /// begins further left, over the edge of the paper. `close` is for the two
    /// lists of a whisper, where all of the row comes out towards the middle.
    pub(super) fn column_row(
        &mut self,
        entry: &crate::battle::Entry,
        area @ [x, y, w, h]: Box2,
        on: bool,
        color: u32,
        close: bool,
    ) {
        // On the lower screen the raised bar has five pixels of black before the
        // frame of its icon, and about three above and below it.
        let u = column_unit(h);
        let px = |v: f32| (v * u).round() as i32;
        let mut end = x + w - 6;
        let (from, mid) = if on && close {
            let ([side, wide], out) = (self.whisper_side([x, w]), px(8.));
            let left = x < 640;
            let bar = [
                if left { side } else { side - out },
                y - px(4.),
                wide + out,
                px(22.),
            ];
            self.edged_bar(bar, Glint::COLUMN);
            let from = if left {
                end = side + wide + out;
                column_icon(area)[0] - px(5.)
            } else {
                bar[0] + px(6.)
            };
            (from, bar[1] + px(9.3))
        } else if on {
            let bar = [x + 6 - px(7.), y - px(4.), w - 12 + px(7.), px(22.)];
            self.edged_bar(bar, Glint::COLUMN);
            (bar[0] + px(6.), bar[1] + px(9.3))
        } else {
            (column_icon(area)[0], y + h / 2)
        };
        let size = px(12.);
        if let Some(icon) = entry.icon {
            self.tile(icon, [from, mid, size], on);
        }
        self.skill_rank(from + size + 4, mid, entry.rank);
        let cost = entry.detail.strip_suffix(" MP");
        let left = from + size + px(2.5);
        let plate = px(25.);
        let right = match (cost, close, on) {
            (_, _, true) => end - px(1.),
            (Some(_), true, _) => column_plate(area)[0] + column_plate(area)[2],
            (Some(_), ..) => end - px(2.),
            _ => end - 6,
        };
        let taken = match (cost, close, on) {
            (None, ..) if entry.detail.is_empty() => 0,
            (None, ..) => 64,
            // Nothing is behind these figures.
            (Some(cost), true, true) => px(14. + 4. * cost.len() as f32),
            (Some(cost), _, true) => px(13. + 7. * cost.len() as f32),
            (Some(_), true, _) => column_plate(area)[2] + 3,
            (Some(_), ..) => plate + px(4.) + 3,
        };
        let height = if on { 28.min(h - 8) } else { 24.min(h - 6) };
        self.iv_text(
            [left, mid - height / 2 + 2, right - taken - left, height],
            color,
            &entry.name,
            0.,
        );
        if let Some(cost) = cost {
            if close {
                self.close_cost([right, mid], [u, CLOSE], cost, on);
            } else {
                self.sheet_cost([right, mid, plate], u, cost, on);
            }
        } else if !entry.detail.is_empty() {
            let ink = if on { 0xffffff } else { 0 };
            self.iv_name([right - 58, mid - 10, 56, 20], ink, &entry.detail, 1.);
        }
    }

    /// The help below such a list. Its lines are as the game breaks them and
    /// of one size, also when one of them has to be made smaller.
    pub(super) fn column_lines(&mut self, [x, y, w, h]: Box2, lines: &[&str]) {
        let room = w - 28;
        let widest = lines
            .iter()
            .filter_map(|line| self.iv_font.text_width(line, 24))
            .max()
            .unwrap_or(0);
        let size = if widest > room {
            (24 * room / widest).max(12)
        } else {
            24
        };
        let step = (h - 6) / 2;
        for (i, line) in lines.iter().take(2).enumerate() {
            let mid = y + 3 + step * i as i32 + step / 2;
            self.iv_text([x + 16, mid - size / 2 + 2, room, size], 0x201e20, line, 0.);
        }
    }

    /// The affinities of the skills still to come, `across` of them to a row.
    pub(super) fn to_come(&mut self, [x, y, w, h]: Box2, future: &[Option<u16>], across: i32) {
        let cell = (w - 16) / across;
        let size = (cell - 20).min(h - 4).clamp(8, 24);
        for (i, icon) in future.iter().enumerate() {
            let x = x + 10 + i as i32 % across * cell;
            let mid = y + i as i32 / across * h + h / 2;
            if let Some(icon) = icon {
                self.tile(*icon, [x, mid, size], false);
            }
            self.iv_text([x + size + 7, mid - 9, 24, 22], 0, "?", 0.);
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

    #[test]
    fn a_narrow_row_has_its_name_between_the_icon_and_the_cost() {
        for step in [30, 38, 41] {
            for width in [240, 262, 322] {
                let row = [18, 100, width, step];
                let ([ix, iy, iw, ih], [px, py, pw, ph]) = (column_icon(row), column_plate(row));
                assert!(ix > 18 && px + pw < 18 + width);
                assert!(px - (ix + iw) >= 110, "{step} {width}");
                // Three quarters of the row, and clear of the lines.
                assert!((ih * 4 - step * 3).abs() <= 3);
                for (y, h) in [(iy, ih), (py, ph)] {
                    assert!(y >= 102 && y + h <= 98 + step, "{step}");
                }
            }
        }
    }

    #[test]
    fn a_cost_is_on_a_plate_unless_its_row_is_raised() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        let mut plate = |on: bool, close: bool| {
            ui.canvas.pixels.fill(tiny_skia::Color::WHITE);
            if close {
                ui.close_cost([300, 100], [2.5, PLATE], "5", on);
            } else {
                ui.sheet_cost([300, 100, 80], 2.5, "5", on);
            }
            ui.canvas.pixel(236, 100).unwrap().red()
        };
        assert_eq!([plate(false, true), plate(false, false)], [0, 0x37]);
        assert_eq!([plate(true, true), plate(true, false)], [255; 2]);
    }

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
