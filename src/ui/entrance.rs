//! In the encounter intro the party slides into the bottom screen one
//! card at a time. Apply that motion to the entire painted card, including
//! numerals, and clip at the HUD edge instead of crossing the battlefield.
use super::*;

#[derive(Default)]
pub(super) struct Entrance {
    history: [[u16; 4]; 4],
    visible: [u16; 4],
    initialized: bool,
    /// They come up from under the screen, all at once.
    rises: bool,
}

impl Entrance {
    pub(super) fn sample(
        &mut self,
        view: &View,
        m: &zakuro_core::memory::Memory,
        frame: u64,
    ) -> bool {
        let positions = match view {
            View::Battle(b) if matches!(b.mode, 0 | 14 | 15) && !b.auto => {
                crate::game::ptr(m, 0x439ca8)
                    .filter(|&base| {
                        // 14 also occurs during a normal attack. Only enter from
                        // the opening phase, or finish the four buffered ticks.
                        b.mode == 0 || self.initialized || m.plain_read32(base + 0x54ac) == Some(0)
                    })
                    .map(|base| {
                        std::array::from_fn(|i| {
                            let address = base + 0x2ba8 + 0x8c * i as u32;
                            (m.plain_read32(address).unwrap_or(0) >> 12).min(320) as u16
                        })
                    })
            }
            _ => None,
        };
        self.advance(frame, positions)
    }

    fn advance(&mut self, frame: u64, positions: Option<[u16; 4]>) -> bool {
        let old = self.visible;
        if let Some(positions) = positions {
            // Resuming a checkpoint mid-battle must not replay the entrance.
            if !self.initialized {
                self.history.fill(positions);
                self.initialized = true;
            }
            self.visible = std::mem::replace(&mut self.history[frame as usize % 4], positions);
        } else if self.initialized {
            *self = Self::default();
        }
        old != self.visible
    }

    /// Where they are as they come and go for a hit in a talk.
    pub(super) fn place(&mut self, way: u16) -> bool {
        let to = [way; 4];
        self.history.fill(to);
        self.initialized = true;
        self.rises = true;
        std::mem::replace(&mut self.visible, to) != to
    }

    pub(super) fn offscreen(&self) -> bool {
        self.visible == [320; 4]
    }

    pub(super) fn arriving(&self, slot: usize) -> bool {
        self.visible[slot] != 0 && !self.rises
    }

    // Some card is still away from its place.
    pub(super) fn sliding(&self) -> bool {
        self.visible != [0; 4]
    }

    pub(super) fn apply(
        &self,
        canvas: &mut impl Surface,
        formation: cards::Formation,
        escort: bool,
    ) {
        if self.visible == [0; 4] {
            return;
        }
        if self.rises {
            return sink(canvas, formation, self.visible[0]);
        }
        let [left, top, width, height] = formation.bounds(0, 0).map(|x| x as usize);
        let step = formation.bounds(1, 0)[0] as usize - left;
        let edge = left + 3 * step + width + 2;
        let (canvas, grid) = canvas.parts();
        let at = |v: usize| (v as f32 * grid.zoom).round() as usize;
        // How far a part `of` its own way across that many steps is.
        let moved = |part: u16, steps: usize, of: f32| {
            ((usize::from(part) * steps) as f32 * grid.zoom / of).round() as usize
        };
        let stride = canvas.width() as usize * 4;
        let rows = canvas.data_mut().chunks_exact_mut(stride);
        let partner = formation.partner_y.map(|y| y as usize);
        let start = at(partner.unwrap_or(top - 2));
        for (y, line) in rows.enumerate().take(at(top + height + 2)).skip(start) {
            if y >= at(top - 2) {
                // Incoming cards remain in slot order. Move the rightmost
                // first so every source stays intact until it has been read.
                for slot in (0..4).rev() {
                    let x = left - 2 + step * slot;
                    let dx = moved(self.visible[slot], step, 79.);
                    // Neighbours share a one-pixel border. The last card
                    // owns the entire outermost edge.
                    let end = if slot == 3 { edge } else { x + step };
                    shift(line, at(x), at(end) - at(x), dx, at(edge));
                }
            } else if partner.is_some_and(|start| y < at(start + 30)) {
                // Partner nameplate follows the second column, even if
                // that party slot is vacant.
                let width = if escort { 314 } else { 270 };
                let dx = moved(self.visible[1], width, 210.);
                shift(line, at(38), at(38 + width) - at(38), dx, at(38 + width));
            }
        }
    }
}

/// Move all there is down by that part of the way out of the screen.
fn sink(canvas: &mut impl Surface, formation: cards::Formation, way: u16) {
    let partner = formation.partner_y.unwrap_or(i32::MAX);
    // The light round a card reaches over it.
    let top = formation.bounds(0, 0)[1].min(partner) - 24;
    let (canvas, grid) = canvas.parts();
    let stride = canvas.width() as usize * 4;
    let full = (720 - top) as f32 * grid.zoom;
    let data = canvas.data_mut();
    let down = (full * f32::from(way) / 320.).round() as usize * stride;
    let down = down.min(data.len());
    data.copy_within(..data.len() - down, down);
    data[..down].fill(0);
}

fn shift(line: &mut [u8], x: usize, width: usize, dx: usize, edge: usize) {
    if dx == 0 {
        return;
    }
    let len = edge.saturating_sub(x + dx).min(width);
    if len > 0 {
        line.copy_within(4 * x..4 * (x + len), 4 * (x + dx));
    }
    line[4 * x..4 * (x + dx.min(width))].fill(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_only_the_slide_and_clears_on_exit() {
        let mut e = Entrance::default();
        e.advance(0, Some([320; 4]));
        for t in 1..5 {
            e.advance(t, Some([265, 320, 320, 320]));
            assert!(e.offscreen());
        }
        assert!(e.advance(5, Some([130, 265, 320, 320])));
        assert_eq!(e.visible, [265, 320, 320, 320]);
        assert!(e.advance(6, None));
        assert!(!e.advance(7, Some([0; 4])));
    }

    #[test]
    fn for_a_hit_in_a_talk_they_come_up_from_below() {
        let mut e = Entrance::default();
        let formation = cards::Formation::new(708, false);
        let [x, top, _, height] = formation.bounds(2, 0);
        let at = |y: i32| ((y * 1280 + x) * 4) as usize;
        assert!(e.place(160));
        assert!(e.sliding() && !e.arriving(2));
        let mut canvas = Pixmap::new(1280, 720).unwrap();
        canvas.data_mut()[at(top)..][..4].fill(255);
        canvas.data_mut()[at(top + height - 1)..][..4].fill(255);
        e.apply(&mut canvas, formation, false);
        let down = (720 - top + 25) / 2;
        assert_eq!(canvas.data()[at(top)], 0);
        assert_eq!(canvas.data()[at(top + down)], 255);
        assert_eq!(canvas.data().iter().filter(|v| **v != 0).count(), 4);
        assert!(e.place(0) && !e.sliding() && !e.place(0));
        // The next fight opens as ever.
        e.advance(0, None);
        e.advance(1, Some([320; 4]));
        assert!(e.arriving(2));
    }

    #[test]
    fn first_card_leaves_no_border_at_the_last_slot() {
        let mut e = Entrance::default();
        e.advance(0, Some([265, 320, 320, 320]));
        let mut canvas = Pixmap::new(1280, 720).unwrap();
        for (partner, escort) in [(false, false), (true, false), (true, true)] {
            let formation = cards::Formation::new(708, partner);
            let [x, top, width, height] = formation.bounds(3, 0);
            for y in [top - 2, top + height + 1] {
                let start = (y as usize * 1280 + (x + width + 1) as usize) * 4;
                canvas.data_mut()[start..start + 4].fill(255);
            }
            if let Some(y) = formation.partner_y {
                let start = ((y as usize + 29) * 1280 + if escort { 351 } else { 307 }) * 4;
                canvas.data_mut()[start..start + 4].fill(255);
            }
            e.apply(&mut canvas, formation, escort);
            assert!(canvas.data().iter().all(|&v| v == 0));
        }
    }

    #[test]
    fn a_finer_canvas_clears_the_same_cards() {
        let mut e = Entrance::default();
        e.advance(0, Some([320; 4]));
        let formation = cards::Formation::new(708, true);
        for zoom in [1.5, 2., 2.37, 3.] {
            let mut canvas = surface::Canvas::new();
            canvas.restart(zoom);
            for slot in 0..4 {
                fill::fill(&mut canvas, formation.bounds(slot, 0), 0xffffff, 255);
            }
            e.apply(&mut canvas, formation, false);
            assert!(canvas.data().iter().all(|&v| v == 0), "{zoom}");
        }
    }

    #[test]
    fn clips_the_complete_card_at_the_formation_edge() {
        let mut line = [0u8; 32];
        line[4..20].fill(11);
        line[28..].fill(25);
        shift(&mut line, 1, 4, 3, 7);
        assert_eq!(&line[..16], &[0; 16]);
        assert_eq!(&line[16..28], &[11; 12]);
        assert_eq!(&line[28..], &[25; 4]);
    }
}
