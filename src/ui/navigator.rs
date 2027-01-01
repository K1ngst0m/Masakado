use super::*;
use crate::chart::Pane;

// Follow the perspective sign itself. Enter and the ordinary movement
// screen can publish exactly the same actions. Projection follows Dagda's
// field overlay, using IV's minimap rectangle and fixed logical canvas.
thread_local! {
    static GATE_TOP: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
    static SIGN_OVER_MAP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// A close elevator can project above and to the left of the display.
// The icon and the extending Enter ribbon are independent draws, even
// while the floor question replaces the field controls. Both share the
// same centre of the marker, 35 units across and 18 down the ribbon.
pub(super) fn fit_near_sign(
    regs: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) {
    use zakuro_gpu::registers::{REG_TEXTURE0_DIMENSIONS, REG_TEXTURE0_FORMAT, REG_TEXTURE_CONFIG};
    if vertices.len() != 4
        || regs[REG_TEXTURE_CONFIG] & 1 == 0
        || regs[REG_TEXTURE0_FORMAT] & 15 != 13
    {
        return;
    }
    let [x, y, z, _] = vertices[0][0];
    let [r, b, t, _] = vertices[3][0];
    let [u, v, ..] = vertices[3][2];
    let (width, height, cx, cy) = match regs[REG_TEXTURE0_DIMENSIONS] {
        0x0100_0040 if (0.16..=1.).contains(&u) => (192. * u, 48., 35., 18.),
        0x0040_0040 if u == 1. && (y - b - 50.).abs() < 0.01 => (50., 50., 25., 25.),
        0x0040_0040 if u == 1. => (48., 48., 24., 24.),
        _ => return,
    };
    if (y - b - height).abs() > 0.01
        || v != 1.
        || vertices[0][2][..2] != [0., 0.]
        || vertices[1][0][0] != x
        || vertices[1][0][2] != z
    {
        return;
    }
    let (dx, dz) = (r - x, t - z);
    let length = dx.hypot(dz);
    if (length - width).abs() > 0.02 {
        return;
    }
    let (dx, dz) = (dx / length, dz / length);
    let [mx, my, mz] = [x + cx * dx, y - cy, z + cx * dz];
    let dot = |[a, b, c, d]: [f32; 4]| a * mx + b * my + c * mz + d;
    let m = &vs.float_uniforms;
    let depth = dot(m[3]);
    if depth <= 0. {
        return;
    }
    // Limit a close icon to 22% of the display height. Base the scale on
    // projected size, so the idle bob doesn't pulse against the top edge.
    let height = 50. * m[0][1] / depth;
    if height <= 0.44 {
        return;
    }
    // Ease in only towards the upper left. The ordinary right-hand
    // ladder prompt uses its own fit around the stationary marker.
    // A lower Check sign at Ichigaya clears this edge. Scaling it
    // towards its bottom corner would put the word behind Flynn.
    let upper = (dot(m[0]) / depth - 0.45) * 2.;
    let approach = upper.min(dot(m[1]) / depth).clamp(0., 1.);
    let scale = (0.44 / height).max(1. - approach).max(0.55);
    if scale >= 1. || !scale.is_finite() {
        return;
    }
    let anchor = [mx + 40. * dx, my - 25., mz + 40. * dz];
    for vertex in vertices {
        for (p, a) in vertex[0].iter_mut().zip(anchor) {
            *p = a + (*p - a) * scale;
        }
    }
}

pub(crate) fn observe_field(
    aspect: f32,
    regs: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) {
    use zakuro_gpu::registers::{REG_TEXTURE0_DIMENSIONS, REG_TEXTURE_CONFIG};
    if vertices.len() != 4 || regs[REG_TEXTURE_CONFIG] & 1 == 0 {
        return;
    }
    let dimensions = regs[REG_TEXTURE0_DIMENSIONS];
    let [x, y, z, _] = vertices[0][0];
    let [u, v, w, _] = vertices[1][0];
    let height = match dimensions {
        0x0040_0040 if (y - v - 50.).abs() < 0.1 => 50.,
        0x0100_0080 => 120.,
        0x0100_0040 | 0x0040_0040 => 48.,
        _ => return,
    };
    if (y - v - height).abs() > 0.1 || x != u || z != w {
        return;
    }
    fit_near_sign(regs, vs, vertices);
    let gate = dimensions == 0x0100_0080;
    if gate || dimensions == 0x0100_0040 {
        fit_strip(vs, vertices, gate, crate::camera::looking_down());
    }
    if SIGN_OVER_MAP.get() && !gate {
        return;
    }
    let (width, height) = extent(aspect);
    let m = &vs.float_uniforms;
    let [left, top, width_map, height_map] = MINI_FRAME;
    let (mut x0, mut x1) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut y0, mut y1) = (f32::INFINITY, f32::NEG_INFINITY);
    for vertex in vertices {
        let [x, y, z, _] = vertex[0];
        let dot = |[a, b, c, d]: [f32; 4]| a * x + b * y + c * z + d;
        let depth = dot(m[3]);
        if !depth.is_finite() || depth <= 0. {
            return;
        }
        // The guest framebuffer is rotated. Its second axis runs right to left.
        let x = 640. - 0.5 * width as f32 * dot(m[1]) / depth;
        let y = 360. - 0.5 * height as f32 * dot(m[0]) / depth;
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        x0 = x0.min(x);
        x1 = x1.max(x);
        y0 = y0.min(y);
        y1 = y1.max(y);
    }
    // A turn in Naraku also sweeps distant, edge-on 64x64 markers
    // across the map. Only let an isolated icon dim the map when it
    // can display a key glyph. Text strips and Enter always count.
    if dimensions == 0x0040_0040 && (x1 - x0).min(y1 - y0) < 16. {
        return;
    }
    if x1 >= left as f32
        && x0 < (left + width_map) as f32
        && y1 >= top as f32
        && y0 < (top + height_map) as f32
    {
        SIGN_OVER_MAP.set(true);
        if gate {
            // The entry arrow has a transparent upper margin. Keep the
            // location label above it when the door is close to the camera.
            let top = (y0 + (y1 - y0) * 0.15).floor() as i32;
            // Fold to the nameplate as a unit. A few exposed map rows
            // above a close sign cannot convey the player's position.
            let edge = if top >= MINI_FRAME[1] + MINI_HEADER {
                MINI_FRAME[1] + MINI_HEADER
            } else {
                MINI_FRAME[1]
            };
            GATE_TOP.set(Some(GATE_TOP.get().map_or(edge, |old| old.min(edge))));
        }
    }
}

// Both the ladder and the gate print A near the end of a padded texture.
// The larger gate has its own arrow and a wider inked area.
fn fit_strip(
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
    gate: bool,
    looking_down: bool,
) {
    let [x, y, z, _] = vertices[0][0];
    let [u, v, w, _] = vertices[3][0];
    let (dx, dz) = (u - x, w - z);
    let (width, height, marker, end) = if gate {
        (240., 120., 64., 232.)
    } else {
        (192., 48., 40., 224.)
    };
    // A rotating ribbon has quantised endpoints (e.g. 191.990 at
    // Shinobazu Pond). Test the length in world units, not squared
    // units. Resolve the full span even before the wipe exposes A.
    let [reveal, bottom, ..] = vertices[3][2];
    if !(0.16..=1.).contains(&reveal)
        || gate && reveal != 1.
        || (dx.hypot(dz) - width * reveal).abs() > 0.03
        || (y - v - height).abs() > 0.1
        || vertices[0][2][..2] != [0., 0.]
        || bottom != 1.
    {
        return;
    }
    let (dx, dz) = (dx / reveal, dz / reveal);
    // Looking down can push the tip of Enter above the display while
    // the text is still visible. Move the whole gate before fitting A.
    let mut y = y;
    if gate && looking_down {
        // The arrow starts 18 units below the padded top of the quad.
        let tip = [x + dx * marker / 256., y - 18., z + dz * marker / 256.];
        let dot = |[a, b, c, d]: [f32; 4]| a * tip[0] + b * tip[1] + c * tip[2] + d;
        let [vertical, _, _, depth, ..] = vs.float_uniforms.as_ref();
        let w = dot(*depth);
        let excess = dot(*vertical) - 0.98 * w;
        let slope = vertical[1] - 0.98 * depth[1];
        if w > 0. && excess > 0. && slope > 0. {
            // Stop following the edge once the arrow centre leaves view.
            let drop = (excess / slope).min(60. - 18.);
            y -= drop;
            for v in vertices.iter_mut() {
                v[0][1] -= drop;
            }
        }
    }
    // Keep the marker fixed and fit the printed key in homogeneous
    // space. Limit the adjustment as the sign leaves view.
    let point = |s: f32, t: f32| [x + dx * s / 256., y - t, z + dz * s / 256.];
    let anchor = point(marker, if gate { 60. } else { 18. });
    let right = |[x, y, z]: [f32; 3]| {
        let dot = |[a, b, c, d]: [f32; 4]| a * x + b * y + c * z + d;
        let depth = dot(vs.float_uniforms[3]);
        let margin = depth * 0.98 + dot(vs.float_uniforms[1]);
        (depth > 0. && margin.is_finite()).then_some(margin)
    };
    let Some(start) = right(anchor) else { return };
    let Some(top) = right(point(end, if gate { 36. } else { 0. })) else {
        return;
    };
    let Some(bottom) = right(point(end, if gate { 84. } else { 36. })) else {
        return;
    };
    let end = top.min(bottom);
    if start <= 0. || end >= 0. {
        return;
    }
    let scale = (start / (start - end)).max(0.75);
    for vertex in vertices {
        for (p, a) in vertex[0].iter_mut().zip(anchor) {
            *p = a + (*p - a) * scale;
        }
    }
}

const ARROW: [Box2; 8] = [
    [-6, -12, 12, 16],
    [-4, -9, 13, 13],
    [-4, -6, 16, 12],
    [-4, -4, 13, 13],
    [-6, -4, 12, 16],
    [-9, -4, 13, 13],
    [-12, -6, 16, 12],
    [-9, -9, 13, 13],
];

const MINI_HEADER: i32 = 43;
const MINI_FRAME: Box2 = [
    Pane::MINI.center[0] - 150,
    Pane::MINI.center[1] - 147,
    300,
    253,
];

#[derive(Default)]
pub(super) struct SignFade {
    hold: u8,
    fade: u8,
    painted: (u8, Option<i32>),
    gate: Option<i32>,
    pub(super) see_through: bool,
    pub(super) always: bool,
}
impl SignFade {
    pub(super) fn sample(&mut self, field: bool) {
        let covered = SIGN_OVER_MAP.replace(false);
        let gate = GATE_TOP.take();
        if !field {
            self.gate = None;
            self.hold = 0;
            self.fade = 0;
            return;
        }
        // A projected sign is still visible after its last guest draw.
        // Bridge alternate frames and brief motion at the map edge.
        self.hold = if covered {
            self.gate = gate;
            24
        } else {
            self.hold.saturating_sub(1)
        };
        self.fade = if self.hold != 0 {
            (self.fade + 4).min(12)
        } else {
            self.fade.saturating_sub(1)
        };
    }
    pub(super) fn changed(&mut self) -> bool {
        if self.fade == 0 {
            self.gate = None;
        }
        let now = (self.fade, self.gate);
        std::mem::replace(&mut self.painted, now) != now
    }
    fn apply(&self, canvas: &mut impl Surface) {
        if self.fade == 0 && !self.always {
            return;
        }
        let t = f32::from(self.fade) / 12.;
        let fade = t * t * (3. - 2. * t);
        let (canvas, grid) = canvas.parts();
        let [x, y, w, h] = grid.place(MINI_FRAME).map(|v| v as usize);
        // Keep the cached panel opaque. A gate covers only the rows below
        // its projected top. A ladder needs the entire panel clear.
        let cover = if self.see_through { 0.5 } else { 1. };
        // Always see-through ignores the signs: the whole panel stays at half.
        let (dim, gate) = if self.always {
            (0.5, None)
        } else {
            let at = |top: i32| (top as f32 * grid.zoom).round() as i32;
            (fade * cover, self.gate.map(at))
        };
        let alpha = 255 - (255. * dim).round() as u16;
        let stride = canvas.width() as usize * 4;
        for (line, row) in canvas
            .data_mut()
            .chunks_exact_mut(stride)
            .enumerate()
            .skip(y)
            .take(h)
        {
            if gate.is_some_and(|top| (line as i32) < top) {
                continue;
            }
            for byte in &mut row[4 * x..4 * (x + w)] {
                *byte = ((u16::from(*byte) * alpha + 127) / 255) as u8;
            }
        }
    }
}

impl Ui {
    pub(super) fn chart(&mut self, c: &crate::chart::Chart, a: &[Action]) {
        if c.failed {
            self.rect([954, 68, 300, 48], 0, 235);
            self.rect([956, 70, 296, 44], 0xd92324, 255);
            self.rect([958, 72, 292, 40], 0, 255);
            self.iv_text([963, 78, 282, 28], 0xff4942, &c.title, 0.5);
            self.sign.apply(&mut self.canvas);
            return self.actions(a);
        }
        if !self.terrain.ready(c) {
            return self.actions(a);
        }
        if c.open {
            self.map_full(c);
            return;
        }
        const CX: i32 = Pane::MINI.center[0];
        const CY: i32 = Pane::MINI.center[1];
        // Closing Mapper does not necessarily centre its camera. Keep
        // the location header tied to Flynn until the real floor changes.
        let label = &c.title;
        let browsing = c.viewed.is_some();
        // Composite the static IV backdrop and name once per floor.
        // Copy the rendered texels directly on subsequent movement ticks.
        let [_, _, wide, high] = self.canvas.place(MINI_FRAME);
        let size = (wide * high * 4) as usize;
        if let Some((_, _, bg)) = self
            .map_panel
            .as_ref()
            .filter(|(t, other, bg)| t == label && *other == browsing && bg.len() == size)
        {
            self.canvas.put(MINI_FRAME, bg);
        } else {
            self.rect(MINI_FRAME, 0, 255);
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
            self.iv_text([CX - 144, CY - 139, 288, 28], 0xffffff, label, 0.5);
            for y in [CY - 102, CY + 100] {
                self.rect([CX - 148, y, 296, 2], 0xe8e8e8, 194);
            }
            let bg = self.canvas.copy(MINI_FRAME);
            self.map_panel = Some((label.clone(), browsing, bg));
        }
        let mut pane = Pane::MINI;
        if let Some(viewed) = &c.viewed {
            // Retain the guest's grey preview without inventing a player
            // marker. Fit its legend inside the existing map damage bounds.
            pane.center[1] -= 16;
            pane.half[1] -= 8;
            self.rect([CX - 148, CY + 68, 296, 32], 0x090808, 255);
            self.rect([CX - 148, CY + 68, 296, 2], 0xffbf42, 245);
            self.iv_name(
                [CX - 144, CY + 72, 288, 24],
                0xffbf42,
                &format!("Map   {viewed}"),
                0.5,
            );
        }
        self.plot(c, pane);
        self.sign.apply(&mut self.canvas);
        if !a.is_empty() {
            self.mini_hit();
            self.actions(&[Action(Pad::ZL, "Map")]);
        }
        for (i, chunk) in a.chunks(2).enumerate() {
            self.actions_at(chunk, CX + 150, CY + 111 + 50 * i as i32)
        }
    }

    // Partial repaints keep the other controls. Only the visible portion
    // of the map can open Mapper, even while a gate moves across it.
    pub(super) fn mini_hit(&mut self) {
        self.hits.retain(|(_, i)| *i != Intent::Key(Pad::ZL));
        let mut hit = MINI_FRAME;
        if self.sign.fade == 12 && !self.sign.see_through && !self.sign.always {
            hit[3] = (self.sign.gate.unwrap_or(hit[1]) - hit[1]).clamp(0, hit[3]);
        }
        if hit[3] > 0 {
            self.hits.push((hit, Intent::Key(Pad::ZL)));
        }
    }

    fn map_full(&mut self, c: &crate::chart::Chart) {
        self.rect([38, 8, 1204, 704], 0, 241);
        self.rect([48, 51, 960, 618], 0xaaaaaa, 255);
        self.art
            .sprite(&mut self.canvas, "commonbg", 0, 0, [48, 54, 960, 612], 1.);
        self.iv_text(
            [58, 16, 940, 30],
            0xffffff,
            c.viewed.as_ref().unwrap_or(&c.title),
            0.5,
        );
        self.plot(c, Pane::FULL);
        self.rect([1022, 54, 208, 36], 0xffa000, 255);
        self.iv_text([1022, 58, 208, 27], 0, "Mapper", 0.5);
        self.silver_paper([1022, 94, 208, 572]);
        let city = c.city();
        if city {
            self.city_locator(c);
        }
        let zoom = if c.zoomed_out { "Zoom in" } else { "Zoom out" };
        for (i, key) in crate::mapper::BUTTONS
            .into_iter()
            .chain([Pad::B])
            .enumerate()
        {
            if city && !matches!(i, 2 | 4) {
                continue;
            }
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
            let ink = if flash > 0 {
                0xbaff36
            } else if enabled {
                0x732107
            } else {
                0x777777
            };
            let area = [1086, y + 41, 132, 22];
            if !self.button_glyph(self.key(key), area, ink, true) {
                self.iv_name(area, ink, self.key(key), 0.);
            }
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
        self.iv_name([54, 680, 426, 22], 0xffffff, help, 0.);
        if c.viewed.is_some() {
            self.iv_name(
                [490, 680, 518, 22],
                0xffbf42,
                &format!("You are in {}", c.title),
                1.,
            );
        }
    }
    fn city_locator(&mut self, c: &crate::chart::Chart) {
        const X: i32 = 1047;
        const Y: i32 = 110;
        self.rect([X - 2, Y - 2, 162, 204], 0, 255);
        self.rect([X, Y, 158, 200], 0x292929, 255);
        let mut town = Pixmap::new(158, 200).unwrap();
        let Some(loc) = self.terrain.city_overview(c, &mut town, [0, 0]) else {
            return;
        };
        crate::iv_art::blit(&mut self.canvas, &town, [X, Y, 158, 200], 1.);
        if let Some([x, y, w, h]) = loc.window {
            let line = 2.min(w).min(h);
            for [u, v, a, b] in [
                [x, y, w, line],
                [x, y + h - line, w, line],
                [x, y, line, h],
                [x + w - line, y, line, h],
            ] {
                self.rect([X + u, Y + v, a, b], 0xffbd33, 255);
            }
        }
        let [x, y] = loc.player;
        let dir = crate::chart::facing(c.heading);
        let index = 1 + dir as u16;
        let [dx, dy, w, h] = ARROW[dir];
        if (0..158).contains(&x) && (0..200).contains(&y) {
            self.art.sprite(
                &mut self.canvas,
                "mapnavi",
                3,
                index,
                [X + x + dx, Y + y + dy, w, h],
                1.,
            );
        }
        self.art.sprite(
            &mut self.canvas,
            "mapnavi",
            3,
            index,
            [1056 - w, 465 - h, w * 2, h * 2],
            1.,
        );
        self.iv_name([1086, 454, 135, 22], 0, "You", 0.);
        self.rect([1043, 496, 25, 17], 0x292929, 255);
        self.rect([1045, 498, 21, 13], 0xffbd33, 255);
        self.rect([1047, 500, 17, 9], 0x292929, 255);
        self.iv_name([1086, 493, 135, 22], 0, "View", 0.);
    }
    // Its texels take whole pixels each. On a canvas between two sizes the
    // map is made at the larger one, and laid down from there.
    fn plot(&mut self, c: &crate::chart::Chart, pane: Pane) {
        let zoom = self.canvas.zoom;
        let times = zoom.ceil().max(1.) as i32;
        if times as f32 == zoom {
            let mut canvas = std::mem::replace(&mut self.canvas.pixels, Pixmap::new(1, 1).unwrap());
            self.plot_on(&mut canvas, c, pane, times);
            self.canvas.pixels = canvas;
            return;
        }
        let [rx, ry] = pane.half.map(|v| v * pane.scale);
        let mut map = Pixmap::new((2 * rx * times) as u32, (2 * ry * times) as u32).unwrap();
        let center = [rx, ry];
        self.plot_on(&mut map, c, Pane { center, ..pane }, times);
        let [x, y] = pane.center;
        let area = [x - rx, y - ry, 2 * rx, 2 * ry];
        crate::iv_art::blit(&mut self.canvas, &map, area, 1.);
    }
    fn plot_on(&self, out: &mut Pixmap, c: &crate::chart::Chart, pane: Pane, times: i32) {
        // Keep the facing sprites at their usual size over the shared anchor.
        let map = if self.close_minimap && c.local_minimap() {
            let scale = 3;
            Pane {
                half: pane.half.map(|r| r * pane.scale / scale),
                scale,
                ..pane
            }
        } else {
            pane
        };
        let [map, pane] = [map, pane].map(|p| p.finer(times));
        self.terrain.draw(c, out, map);
        for &(id, bounds, tint) in &c.markers {
            if let Some(image) = self.art.map_glyph(id) {
                map.glyph(out, image, bounds, tint);
            }
        }
        let Some([px, py]) = c.player else {
            return;
        };
        // IV provides eight distinct facing sprites. Anchor the cyan
        // dot to the player's tile, not to the varying sprite center.
        let dir = crate::chart::facing(c.heading);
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
            (0, cone, ARROW)
        };
        for (base, [x, y, w, h], alpha) in [(3009, cone[dir], 138), (3001, arrow[dir], 255)] {
            if let Some(image) = self.art.map_glyph(offset + base + dir as u16) {
                pane.glyph(out, image, [px + x, py + y, w, h], [255, 255, 255, alpha]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zakuro_gpu::registers::{REG_TEXTURE0_DIMENSIONS, REG_TEXTURE_CONFIG};
    use zakuro_gpu::shader::ShaderUnit;

    #[test]
    fn a_finer_canvas_has_the_same_map() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        let (terrain, mut chart) = crate::chart::sample();
        ui.terrain = terrain;
        for (open, close, pane) in [
            (false, true, Pane::MINI),
            (false, false, Pane::MINI),
            (true, true, Pane::FULL),
        ] {
            chart.open = open;
            ui.close_minimap = close;
            let [one, two, odd] = [1., 2., 1.5].map(|zoom| {
                ui.canvas.restart(zoom);
                ui.plot(&chart, pane);
                ui.canvas.pixels.clone()
            });
            assert!(one.data().iter().any(|&c| c != 0));
            for (i, p) in two.pixels().iter().enumerate() {
                let (x, y) = (i % 2560, i / 2560);
                assert_eq!(*p, one.pixels()[y / 2 * 1280 + x / 2]);
            }
            // Covers the same area between two sizes, but for a softer edge.
            let covered = |map: &Pixmap| map.pixels().iter().filter(|p| p.alpha() > 0).count();
            let [now, due] = [covered(&odd) * 4, covered(&one) * 9];
            assert!(now.abs_diff(due) * 100 < due, "{now} {due}");
        }
    }

    #[test]
    fn only_projected_signs_crossing_the_map_dim_it() {
        let mut vs = ShaderUnit::new();
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE_CONFIG] = 1;
        vs.float_uniforms[0] = [0., 1., 0., 0.];
        vs.float_uniforms[1] = [1., 0., 0., 0.];
        vs.float_uniforms[3] = [0., 0., 1., 0.];
        for aspect in [1.6, 16. / 9., 21. / 9.] {
            for (texture, x, z, h, covered) in [
                (0x01000080, 55., 200., 120., true),
                (0x01000040, 55., 200., 48., true),
                (0x00400040, 55., 200., 48., true),
                (0x01000080, 180., 200., 120., false),
                (0x01000080, 55., -200., 120., false),
                (0x01000080, 55., 200., -16., false),
                (0x00200020, 55., 200., 120., false),
            ] {
                regs[REG_TEXTURE0_DIMENSIONS] = texture;
                let mut quad =
                    [(x, 90.), (x, 90. - h), (x - 200., 90.), (x - 200., 90. - h)].map(|(x, y)| {
                        let mut v = [[0.; 4]; 16];
                        v[0] = [x, y, z, 1.];
                        v
                    });
                let original = quad;
                observe_field(aspect, &regs, &vs, &mut quad);
                assert_eq!(quad, original);
                assert_eq!(SIGN_OVER_MAP.replace(false), covered);
            }
        }
    }

    #[test]
    fn elevator_stays_attached_as_the_ribbon_expands_and_the_floor_picker_opens() {
        use zakuro_gpu::registers::REG_TEXTURE0_FORMAT;
        // 173-hare, f4119. The unscaled marker runs off both edges.
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[0] = [0., 2.5993195, -0.1732694, -687.89014];
        vs.float_uniforms[3] = [0., -0.06651192, -0.9977856, -803.94135];
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE_CONFIG] = 1;
        regs[REG_TEXTURE0_FORMAT] = 13;
        for aspect in [1.6, 16. / 9., 21. / 9.] {
            vs.float_uniforms[1] = [-1.62818, 0., 0., 65.12628].map(|a| a * 1.6 / aspect);
            let make = |x: f32, y: f32, w: f32, h: f32, end: f32| {
                [(0., 0.), (0., 1.), (1., 0.), (1., 1.)].map(|(s, t)| {
                    let mut a = [[0.; 4]; 16];
                    a[0] = [x + s * w, y - t * h, -1000., 1.];
                    a[2] = [s * end, t, 0., 1.];
                    a
                })
            };
            for i in 1..=6 {
                let w = i as f32 * 32.;
                let mut marker = make(-85., 282.51172, 50., 50., 1.);
                let mut ribbon = make(-95., 275.51172, w, 48., w / 192.);
                for (dims, quad) in [(0x0040_0040, &mut marker), (0x0100_0040, &mut ribbon)] {
                    regs[REG_TEXTURE0_DIMENSIONS] = dims;
                    let mut in_dialogue = *quad;
                    observe_dialogue(aspect, &regs, &vs, &mut in_dialogue);
                    observe_field(aspect, &regs, &vs, quad);
                    assert_eq!(in_dialogue, *quad);
                    for v in quad {
                        let [x, y, z, _] = v[0];
                        let dot = |[a, b, c, d]: [f32; 4]| a * x + b * y + c * z + d;
                        for k in 0..2 {
                            assert!(dot(vs.float_uniforms[k]).abs() < dot(vs.float_uniforms[3]));
                        }
                    }
                }
                let scale = (marker[3][0][0] - marker[0][0][0]) / 50.;
                assert!((0.55..1.).contains(&scale));
                assert!((ribbon[3][0][0] - ribbon[0][0][0] - scale * w).abs() < 0.001);
                assert!((marker[0][0][0] - ribbon[0][0][0] - scale * 10.).abs() < 0.001);
                assert!((marker[0][0][1] - ribbon[0][0][1] - scale * 7.).abs() < 0.001);
            }
        }
    }

    #[test]
    fn check_by_the_reactor_keeps_its_height_above_flynn() {
        use zakuro_gpu::registers::REG_TEXTURE0_FORMAT;
        // 214-palace, f4177. Same 192 x 48 ribbon below the upper edge.
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[0] = [0., 2.5993192, -0.17327468, -367.37424];
        vs.float_uniforms[1] = [-1.62818, 0., 0., 65.1271];
        vs.float_uniforms[3] = [0., -0.06651395, -0.99778557, 290.02222];
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE_CONFIG] = 1;
        regs[REG_TEXTURE0_FORMAT] = 13;
        for (dim, x, y, w) in [
            (0x0100_0040, -95., 194.79102, 192.),
            (0x0040_0040, -84., 200.79102, 48.),
        ] {
            regs[REG_TEXTURE0_DIMENSIONS] = dim;
            let mut quad = [(0., 0.), (0., 1.), (1., 0.), (1., 1.)].map(|(s, t)| {
                let mut v = [[0.; 4]; 16];
                v[0] = [x + s * w, y - t * 48., 80., 1.];
                v[2] = [s, t, 0., 1.];
                v
            });
            let before = quad;
            observe_field(1.6, &regs, &vs, &mut quad);
            assert_eq!(quad, before);
        }
    }

    #[test]
    fn downward_tilt_keeps_the_whole_naraku_gate_below_the_top_edge() {
        // 22-deck, second stratum, facing the door at maximum down tilt.
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[0] = [-1.0969484, 2.3628337, -0.014360236, -150.72864];
        vs.float_uniforms[1] = [-0.021446155, -6.191832e-5, 1.6280389, 6382.737];
        vs.float_uniforms[3] = [-0.9069283, -0.42111528, -0.011962982, 596.59674];
        let quad = [(0., 0.), (0., 1.), (1., 0.), (1., 1.)].map(|(s, t)| {
            let mut v = [[0.; 4]; 16];
            v[0] = [-816., 241.96289 - 120. * t, -3850. - 240. * s, 1.];
            v[2] = [s, t, 0., 1.];
            v
        });
        let tip = |y: f32| {
            let dot = |[a, b, c, d]: [f32; 4]| -816. * a + (y - 18.) * b - 3910. * c + d;
            dot(vs.float_uniforms[0]) / dot(vs.float_uniforms[3])
        };
        let mut fitted = quad;
        fit_strip(&vs, &mut fitted, true, false);
        assert_eq!(fitted, quad);
        assert!(tip(fitted[0][0][1]) > 1.);
        fit_strip(&vs, &mut fitted, true, true);
        assert!((tip(fitted[0][0][1]) - 0.98).abs() < 0.0001);
        let drop = quad[0][0][1] - fitted[0][0][1];
        for (before, after) in quad.into_iter().zip(fitted) {
            assert!((before[0][1] - after[0][1] - drop).abs() < 0.0001);
            assert_eq!(before[0][0], after[0][0]);
            assert_eq!(before[0][2], after[0][2]);
            assert_eq!(before[2], after[2]);
        }
    }

    #[test]
    fn palace_gate_preserves_arrow_and_clears_the_projected_key() {
        // 217-morning, north entrance after the camera approaches the door.
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[0] = [0., 2.5993137, -0.1733512, -2878.1274];
        vs.float_uniforms[3] = [0., -0.06654332, -0.9977835, -6647.7495];
        let quad = [(0., 0.), (0., 1.), (1., 0.), (1., 1.)].map(|(s, t)| {
            let mut v = [[0.; 4]; 16];
            v[0] = [2126. + 240. * s, 706.22656 - 120. * t, -6988., 1.];
            v[2] = [s, t, 0., 1.];
            v
        });
        for aspect in [1.6, 16. / 9., 21. / 9.] {
            vs.float_uniforms[1] = [-1.62818, 0., 0., 3507.537].map(|v| v * 1.6 / aspect);
            let mut fitted = quad;
            fit_strip(&vs, &mut fitted, true, true);
            if aspect > 2. {
                assert_eq!(quad, fitted);
                continue;
            }
            let [x, y, z, _] = fitted[0][0];
            let k = (fitted[3][0][0] - x) / 240.;
            assert!((0.75..=1.).contains(&k));
            assert!((x + 60. * k - 2186.).abs() < 0.001);
            for h in [36., 84.] {
                let dot =
                    |[a, b, c, d]: [f32; 4]| a * (x + 217.5 * k) + b * (y - h * k) + c * z + d;
                assert!(-dot(vs.float_uniforms[1]) / dot(vs.float_uniforms[3]) <= 0.981);
            }
        }
    }

    #[test]
    fn partial_map_redraw_removes_the_hidden_click_target() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let click = |ui: &Ui, y| ui.hit((1100. / 1280., y / 720.), false);
        let map = Some(Intent::Key(Pad::ZL));
        ui.mini_hit();
        assert_eq!(click(&ui, 210.), map);
        for _ in 0..3 {
            SIGN_OVER_MAP.set(true);
            GATE_TOP.set(Some(MINI_FRAME[1] + MINI_HEADER));
            ui.sign.sample(true);
        }
        ui.canvas.fill(tiny_skia::Color::WHITE);
        ui.sign.apply(&mut ui.canvas);
        ui.mini_hit();
        for (y, opacity) in [(91, 255), (210, 0)] {
            assert_eq!(ui.canvas.pixel(1100, y).unwrap().alpha(), opacity);
            assert_eq!(click(&ui, y as f32), if opacity == 0 { None } else { map });
        }
        SIGN_OVER_MAP.set(true);
        ui.sign.sample(true);
        ui.mini_hit();
        assert_eq!(click(&ui, 91.), None);
        assert_eq!(click(&ui, 210.), None);
        ui.sign.sample(false);
        ui.mini_hit();
        assert_eq!(click(&ui, 210.), map);
        assert_eq!(ui.hits.len(), 1);
    }

    #[test]
    fn ladder_key_fits_the_right_edge_without_detaching_from_the_marker() {
        // 142-matchbox, f4029, Shelter Ruins. The unmodified label loses
        // half its A on Deck. The same camera on ultrawide needs no change.
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[3] = [-0.3880463, 0.67076534, -0.6320553, -2230.7747];
        let quad = [(0., 0.), (0., 1.), (1., 0.), (1., 1.)].map(|(s, t)| {
            let mut vertex = [[0.; 4]; 16];
            vertex[0] = [-1245. + 192. * s, 234.55 - 48. * t, -2850., 1.];
            vertex[2] = [s, t, 0., 1.];
            vertex
        });
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE_CONFIG] = 1;
        regs[REG_TEXTURE0_DIMENSIONS] = 0x0100_0040;
        for aspect in [1.6, 16. / 9., 21. / 9.] {
            vs.float_uniforms[1] =
                [-1.3875189, 5.483e-5, 0.85191643, 760.8737].map(|v| v * 1.6 / aspect);
            let mut fitted = quad;
            SIGN_OVER_MAP.set(true);
            observe_field(aspect, &regs, &vs, &mut fitted);
            SIGN_OVER_MAP.set(false);
            if aspect > 2. {
                assert_eq!(fitted, quad);
                continue;
            }
            let [x, y, z, _] = fitted[0][0];
            let scale = (fitted[3][0][0] - x) / 192.;
            assert!((0.75..1.).contains(&scale));
            assert!((x + 30. * scale + 1215.).abs() < 0.001);
            assert!((y - 18. * scale - 216.55).abs() < 0.001);
            let dot =
                |[a, b, c, d]: [f32; 4]| a * (x + 168. * scale) + b * (y - 36. * scale) + c * z + d;
            let right = -dot(vs.float_uniforms[1]) / dot(vs.float_uniforms[3]);
            assert!((0.979..=0.981).contains(&right));
        }
    }

    #[test]
    fn oblique_pond_ribbon_fits_during_the_whole_wipe() {
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[3] = [0.69893456, 0.6707532, -0.24815471, -1447.4904];
        for aspect in [1.6, 16. / 9., 21. / 9.] {
            vs.float_uniforms[1] =
                [-0.5448184, 6.448779e-5, -1.5343217, 2136.3706].map(|v| v * 1.6 / aspect);
            let mut origin = None;
            for n in 1..=6 {
                let u = n as f32 / 6.;
                let mut quad = [(0., 0.), (0., 1.), (u, 0.), (u, 1.)].map(|(s, t)| {
                    let mut v = [[0.; 4]; 16];
                    v[0] = [
                        2256.4063 - 39.90625 * s,
                        338.8086 - 48. * t,
                        551.8125 + 187.79688 * s,
                        1.,
                    ];
                    v[2] = [s, t, 0., 1.];
                    v
                });
                fit_strip(&vs, &mut quad, false, true);
                let [x, y, z, _] = quad[0][0];
                let [r, b, d, _] = quad[3][0];
                let first: f32 = *origin.get_or_insert(x);
                assert!((x - first).abs() < 0.01);
                let dot = |[a, b, c, d]: [f32; 4]| a * x + b * y + c * z + d;
                assert!(dot(vs.float_uniforms[3]) > 0.);
                let [x, y, z] = [
                    x + (r - x) * 0.875 / u,
                    y + (b - y) * 0.75,
                    z + (d - z) * 0.875 / u,
                ];
                let dot = |[a, b, c, d]: [f32; 4]| a * x + b * y + c * z + d;
                assert!(-dot(vs.float_uniforms[1]) / dot(vs.float_uniforms[3]) <= 0.981);
            }
        }
    }

    #[test]
    fn distant_edge_on_icon_does_not_dim_map_during_a_turn() {
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE_CONFIG] = 1;
        regs[REG_TEXTURE0_DIMENSIONS] = 0x0040_0040;
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[0] = [0., 1., 0., 0.];
        vs.float_uniforms[1] = [1., 0., 0., 0.];
        vs.float_uniforms[3] = [0., 0., 1., 0.];
        // Project to an 11 x 21 box in the minimap, like the remote
        // marker at f10770 of 58-breakfast.
        let mut quad =
            [(-540., 260.), (-540., 212.), (-555., 260.), (-555., 212.)].map(|(x, y)| {
                let mut v = [[0.; 4]; 16];
                v[0] = [x, y, 900., 1.];
                v
            });
        observe_field(1.6, &regs, &vs, &mut quad);
        assert!(!SIGN_OVER_MAP.replace(false));
        regs[REG_TEXTURE0_DIMENSIONS] = 0x0100_0040;
        observe_field(1.6, &regs, &vs, &mut quad);
        assert!(SIGN_OVER_MAP.replace(false));
    }

    #[test]
    fn map_fade_bridges_scanout_and_resets_on_another_page() {
        let mut sign = SignFade::default();
        let mut image = Pixmap::new(1280, 720).unwrap();
        image.fill(tiny_skia::Color::WHITE);
        for i in 0..3 {
            SIGN_OVER_MAP.set(i != 1);
            sign.sample(true);
        }
        assert!(sign.changed());
        sign.apply(&mut image);
        for (x, y, expected) in [
            (953, 64, 255),
            (954, 64, 0),
            (1253, 316, 0),
            (1254, 316, 255),
            (1253, 317, 255),
        ] {
            let at = (y * 1280 + x) * 4;
            assert_eq!(&image.data()[at..at + 4], &[expected; 4]);
        }
        for _ in 0..23 {
            sign.sample(true);
        }
        assert!(!sign.changed());
        for _ in 0..12 {
            sign.sample(true);
            assert!(sign.changed());
        }
        assert_eq!(sign.fade, 0);
        SIGN_OVER_MAP.set(true);
        sign.sample(true);
        sign.sample(false);
        assert!(!sign.changed());
        assert_eq!(sign.hold, 0);
    }
}
