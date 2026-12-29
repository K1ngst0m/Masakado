//! The canvas of host controls. Pages lay out on a 1280x720 grid, and may be
//! painted at the window's own resolution.
use super::{Box2, View};
use tiny_skia::Pixmap;

/// Where the grid lies on a surface.
#[derive(Clone, Copy)]
pub(crate) struct Grid {
    /// Pixels to a step.
    pub zoom: f32,
    /// Pixels everything is moved by, so that a moving card stays rigid.
    pub shift: [i32; 2],
}

impl Grid {
    pub fn place(self, bounds: Box2) -> Box2 {
        let [x, y, w, h] = place(bounds, self.zoom);
        [x + self.shift[0], y + self.shift[1], w, h]
    }

    /// A box for text. Its size never depends on where it lies, or letters
    /// would change size as they move.
    pub fn line(self, bounds: Box2) -> Box2 {
        let [x, y, ..] = self.place(bounds);
        let [w, h] = [bounds[2], bounds[3]].map(|v| (v as f32 * self.zoom).round() as i32);
        [x, y, w, h]
    }
}

/// Something to paint controls on, and the grid they are laid out on.
pub(crate) trait Surface {
    fn parts(&mut self) -> (&mut Pixmap, Grid);
}

impl Surface for Pixmap {
    fn parts(&mut self) -> (&mut Pixmap, Grid) {
        let grid = Grid {
            zoom: 1.,
            shift: [0; 2],
        };
        (self, grid)
    }
}

pub(super) struct Canvas {
    pub pixels: Pixmap,
    pub zoom: f32,
    pub shift: [i32; 2],
}

impl Surface for Canvas {
    fn parts(&mut self) -> (&mut Pixmap, Grid) {
        let grid = Grid {
            zoom: self.zoom,
            shift: self.shift,
        };
        (&mut self.pixels, grid)
    }
}

impl std::ops::Deref for Canvas {
    type Target = Pixmap;
    fn deref(&self) -> &Pixmap {
        &self.pixels
    }
}

impl std::ops::DerefMut for Canvas {
    fn deref_mut(&mut self) -> &mut Pixmap {
        &mut self.pixels
    }
}

impl Canvas {
    pub fn new() -> Self {
        Self {
            pixels: Pixmap::new(1280, 720).unwrap(),
            zoom: 1.,
            shift: [0; 2],
        }
    }

    /// Where a box of the grid lands now.
    pub fn place(&mut self, bounds: Box2) -> Box2 {
        self.parts().1.place(bounds)
    }

    /// Clear for a page, at `zoom` pixels to a step of the grid.
    pub fn restart(&mut self, zoom: f32) {
        let [_, _, w, h] = place([0, 0, 1280, 720], zoom).map(|v| v as u32);
        if (self.pixels.width(), self.pixels.height()) == (w, h) {
            self.pixels.data_mut().fill(0);
        } else {
            self.pixels = Pixmap::new(w, h).unwrap();
        }
        self.zoom = zoom;
        self.shift = [0; 2];
    }
}

/// A box of the grid in pixels. Boxes that touch still touch.
pub(crate) fn place([x, y, w, h]: Box2, zoom: f32) -> Box2 {
    if zoom == 1. {
        return [x, y, w, h];
    }
    let edge = |v: i32| (v as f32 * zoom).round() as i32;
    let (l, t) = (edge(x), edge(y));
    [l, t, edge(x + w) - l, edge(y + h) - t]
}

/// Pages whose every mark goes through a `Surface`. The rest copy whole rows
/// of a 1280x720 canvas.
pub(super) fn scales(view: &View) -> bool {
    matches!(
        view,
        View::Shop(_)
            | View::Town(_)
            | View::Terminal(_)
            | View::Transit(..)
            | View::Files { .. }
            | View::FilePrompt(_)
            | View::FileTransfer { .. }
            | View::Title { .. }
            | View::Choice { .. }
            | View::Camp(_)
            | View::Inventory(_)
            | View::Challenges(_)
            | View::Apps(_)
            | View::PlayLog(_)
            | View::Skills(_)
            | View::Status(_)
            | View::RosterExit { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_keeps_its_size_wherever_it_moves() {
        for zoom in [1., 1.25, 1.5, 1.875, 2., 2.37, 3.] {
            let grid = Grid {
                zoom,
                shift: [0; 2],
            };
            let [_, _, w, h] = grid.line([106, 0, 500, 22]);
            for y in 600..660 {
                let line = grid.line([106, y, 500, 22]);
                assert_eq!(line[2..], [w, h]);
                assert_eq!(line[..2], grid.place([106, y, 500, 22])[..2]);
            }
        }
    }

    #[test]
    fn boxes_that_touch_still_touch_at_any_zoom() {
        for zoom in [1., 1.25, 1.5, 2., 2.37, 3.] {
            for x in 0..60 {
                let [l, _, w, _] = place([x, 0, 7, 1], zoom);
                assert_eq!(l + w, place([x + 7, 0, 5, 1], zoom)[0]);
            }
        }
    }
}
