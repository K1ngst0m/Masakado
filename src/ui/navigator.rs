use super::*;
use crate::chart::Pane;
impl Ui {
    pub(super) fn chart(&mut self, c: &crate::chart::Chart, a: &[Action]) {
        if !self.terrain.ready(c) {
            return self.actions(a);
        }
        if c.open {
            self.map_full(c);
            return;
        }
        const CX: i32 = 1104;
        const CY: i32 = 211;
        // Composite the static IV backdrop and name once per floor.
        // Copy the rendered texels directly on subsequent movement ticks.
        if let Some((_, bg)) = self.map_panel.as_ref().filter(|(t, _)| t == &c.title) {
            for (idx, row) in bg.data().chunks_exact(300 * 4).enumerate() {
                let start = ((CY as usize - 147 + idx) * 1280 + CX as usize - 150) * 4;
                self.canvas.data_mut()[start..start + row.len()].copy_from_slice(row);
            }
        } else {
            self.rect([CX - 150, CY - 147, 300, 253], 0, 255);
            self.art.sprite(
                &mut self.canvas,
                "commonbg",
                0,
                0,
                [CX - 148, CY - 102, 296, 204],
                1.,
            );
            for d in 0..41 {
                let v = 51 - (d * 49 / 40) as u32;
                self.rect([CX - 148, CY - 145 + d, 296, 1], v * 0x10101, 255);
            }
            self.iv_text([CX - 144, CY - 139, 288, 28], 0xffffff, &c.title, 0.5);
            for y in [CY - 102, CY + 100] {
                self.rect([CX - 148, y, 296, 2], 0xe8e8e8, 194);
            }
            if let Some(bg) = self
                .canvas
                .clone_rect(tiny_skia::IntRect::from_xywh(CX - 150, CY - 147, 300, 253).unwrap())
            {
                self.map_panel = Some((c.title.clone(), bg));
            }
        }
        self.plot(c, Pane::MINI);
        if !a.is_empty() {
            self.hits
                .push(([CX - 150, CY - 147, 300, 253], Intent::Key(Pad::ZL)));
            self.actions(&[Action(Pad::ZL, "Map")]);
        }
        for (i, chunk) in a.chunks(2).enumerate() {
            self.actions_at(chunk, CX + 150, CY + 111 + 50 * i as i32)
        }
    }

    fn map_full(&mut self, c: &crate::chart::Chart) {
        self.rect([38, 8, 1204, 704], 0, 241);
        self.rect([48, 51, 960, 618], 0xaaaaaa, 255);
        self.art
            .sprite(&mut self.canvas, "commonbg", 0, 0, [48, 54, 960, 612], 1.);
        self.iv_text([58, 16, 940, 30], 0xffffff, &c.title, 0.5);
        self.plot(c, Pane::FULL);
        self.rect([1022, 54, 208, 36], 0xffa000, 255);
        self.iv_text([1022, 58, 208, 27], 0, "Mapper", 0.5);
        self.silver_paper([1022, 94, 208, 572]);
        let zoom = if c.zoomed_out { "Zoom in" } else { "Zoom out" };
        for (i, key) in crate::mapper::BUTTONS
            .into_iter()
            .chain([Pad::B])
            .enumerate()
        {
            let y = 126 + 109 * i as i32;
            let enabled = c.buttons.get(i).copied().unwrap_or(true);
            let area = [1022, y - 9, 208, 90];
            let flash = c.pressed.get(i).copied().unwrap_or_default();
            let lit = enabled || flash > 0;
            if flash > 0 {
                self.rect(area, 0xb40000, 255);
                self.rect([area[0] + 3, area[1] + 3, 202, 84], 0, 255 - flash * 22);
            } else if i != 0 {
                self.rect([1030, y - 18, 192, 2], 0, 120);
            }
            if i < 4 {
                let id = [21, if c.zoomed_out { 22 } else { 24 }, 23, 25][i];
                self.art.sprite(
                    &mut self.canvas,
                    "mapnavi",
                    4,
                    id,
                    [1035, y, 44, 44],
                    if lit { 1. } else { 0.4 },
                );
            }
            let color = if flash > 0 {
                0xffffff
            } else if enabled {
                0
            } else {
                0x717171
            };
            self.iv_name(
                [1086, y + 9, 138, 22],
                color,
                ["Floor up", zoom, "Center", "Floor down", "Close"][i],
                0.,
            );
            self.iv_name(
                [1086, y + 41, 132, 22],
                if flash > 0 {
                    0xbaff36
                } else if enabled {
                    0x732107
                } else {
                    0x777777
                },
                self.key(key),
                0.,
            );
            if enabled {
                self.hits.push((area, Intent::Key(key)));
            }
        }
        let pan;
        let help = if self.gamepad.is_some() {
            "Left stick / D-pad   Pan"
        } else {
            pan = format!("Drag / {}   Pan", self.bindings.move_keys().join(" "));
            &pan
        };
        self.iv_name([54, 680, 650, 22], 0xffffff, help, 0.);
        if c.player.is_none() {
            self.iv_name([630, 680, 378, 22], 0xffab00, "Viewing another floor", 1.);
        }
    }
    fn plot(&mut self, c: &crate::chart::Chart, pane: Pane) {
        self.terrain.draw(c, &mut self.canvas, pane);
        for &(id, bounds, tint) in &c.markers {
            if let Some(image) = self.art.map_glyph(id) {
                pane.glyph(&mut self.canvas, image, bounds, tint);
            }
        }
        let Some([px, py]) = c.player else {
            return;
        };
        // IV provides eight distinct facing sprites. Anchor the cyan
        // dot to the player's tile, not to the varying sprite center.
        let dir = crate::chart::facing(c.heading);
        let arrow = [
            [-6, -12, 12, 16],
            [-4, -9, 13, 13],
            [-4, -6, 16, 12],
            [-4, -4, 13, 13],
            [-6, -4, 12, 16],
            [-9, -4, 13, 13],
            [-12, -6, 16, 12],
            [-9, -9, 13, 13],
        ];
        let cone = [
            [-14, -18, 28, 19],
            [0, -18, 18, 18],
            [-1, -14, 19, 28],
            [0, 0, 18, 18],
            [-14, -1, 28, 19],
            [-18, 0, 18, 18],
            [-18, -14, 19, 28],
            [-18, -18, 18, 18],
        ];
        let small_arrow = [
            [-3, -6, 6, 8],
            [-2, -5, 7, 7],
            [-2, -3, 8, 6],
            [-2, -2, 7, 7],
            [-3, -2, 6, 8],
            [-5, -2, 7, 7],
            [-6, -3, 8, 6],
            [-5, -5, 7, 7],
        ];
        let small_cone = [
            [-7, -9, 14, 9],
            [0, -9, 9, 9],
            [0, -7, 9, 14],
            [0, 0, 9, 9],
            [-7, 0, 14, 9],
            [-9, 0, 9, 9],
            [-9, -7, 9, 14],
            [-9, -9, 9, 9],
        ];

        let (offset, cone, arrow) = if c.zoomed_out {
            (20, small_cone, small_arrow)
        } else {
            (0, cone, arrow)
        };
        for (base, [x, y, w, h], alpha) in [(3009, cone[dir], 138), (3001, arrow[dir], 255)] {
            if let Some(image) = self.art.map_glyph(offset + base + dir as u16) {
                pane.glyph(
                    &mut self.canvas,
                    image,
                    [px + x, py + y, w, h],
                    [255, 255, 255, alpha],
                );
            }
        }
    }
}
