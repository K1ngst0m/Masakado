//! Change the game's perspective at camera setup and at direct matrix construction.
pub use mido::camera::projection::{matches_top, state, BASE, TALL, ULTRA, WIDE};
use zakuro_aot::{AotExecContext, OverrideFn};
pub const HOOKS: &[(u32, OverrideFn)] = &[(0x2c1ffc, camera), (0x2b761c, perspective)];

pub const UPDATE_HOOKS: &[(u32, OverrideFn)] =
    &[(0x2c1e30, updated_camera), (0x2b72dc, updated_perspective)];

// On the Tokyo map, camera setup builds two projections. Visibility tests
// use the first (+0xa8), which changes guest work and even the audio mix.
// Keep the guest frustum for that call only. The display still uses the
// requested aspect. Ultrawide needs the wider frustum to draw edge tiles.
fn map_frustum(lr: u32, aspect: f32, original: u32) -> u64 {
    if lr == 0x2665d8 && aspect <= WIDE && matches_top(f32::from_bits(original)) {
        u64::from(original)
    } else {
        0
    }
}

fn visibility_aspect(lr: u32, saved: u64) -> Option<u32> {
    (lr == 0x2c203c && saved != 0).then_some(saved as u32)
}

/// The AOT entry expects the original PC, ARM state, and one live guest call.
/// Do not retain a Rust borrow while the original can call another override.
unsafe fn run<const UPDATED: bool>(
    ec: *mut AotExecContext,
    body: *const u8,
    index: usize,
    s: usize,
) {
    let context = &mut *ec;
    let cpu = &mut context.ctx;
    cpu.r[15] = if UPDATED { UPDATE_HOOKS } else { HOOKS }[index].0;
    let lr = match (UPDATED, cpu.r[14]) {
        (true, 0x2663ac) => 0x2665d8,
        (true, 0x2c1e70) => 0x2c203c,
        (true, _) => 0,
        (false, lr) => lr,
    };
    cpu.thumb = 0;
    if cpu.depth >= 2048 {
        cpu.exit = recomp_abi::EXIT_UNWIND;
        return;
    }
    let aspect = f32::from_bits(context.plugin_state.0[0] as u32);
    let previous = context.plugin_state.0[3];
    let original = *cpu.vfp.add(s);
    if index == 0 {
        context.plugin_state.0[3] = map_frustum(lr, aspect, original);
    }
    if let Some(bits) = visibility_aspect(lr, previous).filter(|_| index == 1) {
        *cpu.vfp.add(s) = bits;
    } else if aspect != BASE && matches_top(f32::from_bits(original)) {
        *cpu.vfp.add(s) = aspect.to_bits();
        context.plugin_state.0[1 + index] = context.plugin_state.0[1 + index].wrapping_add(1);
    }
    let call: OverrideFn = std::mem::transmute(context.aot_enter_ptr);
    cpu.depth += 1;
    call(ec, body);
    (*ec).ctx.depth -= 1;
    if index == 0 {
        (*ec).plugin_state.0[3] = previous;
    }
}
macro_rules! export {
    ($name:ident,$i:expr,$s:expr,$updated:literal) => {
        #[cfg(target_arch = "x86_64")]
        unsafe extern "sysv64" fn $name(ec: *mut AotExecContext, body: *const u8) {
            run::<$updated>(ec, body, $i, $s)
        }
        #[cfg(target_arch = "aarch64")]
        unsafe extern "C" fn $name(ec: *mut AotExecContext, body: *const u8) {
            run::<$updated>(ec, body, $i, $s)
        }
    };
}
export!(camera, 0, 3, false);
export!(perspective, 1, 1, false);
export!(updated_camera, 0, 3, true);
export!(updated_perspective, 1, 1, true);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tokyo_keeps_only_the_visibility_matrix_native() {
        let bits = BASE.to_bits();
        for aspect in [TALL, WIDE] {
            let saved = map_frustum(0x2665d8, aspect, bits);
            assert_eq!(visibility_aspect(0x2c203c, saved), Some(bits));
            assert_eq!(visibility_aspect(0x2c2070, saved), None);
        }
        assert_eq!(map_frustum(0x2665d8, ULTRA, bits), 0);
        assert_eq!(map_frustum(0x2665d8, TALL, (4f32 / 3.).to_bits()), 0);
        assert_eq!(map_frustum(0, WIDE, bits), 0);
        assert_eq!(visibility_aspect(0x2c203c, 0), None);
    }
    #[test]
    fn change_top_only_once() {
        assert!(matches_top(5. / 3.));
        for x in [4. / 3., TALL, WIDE, ULTRA, f32::NAN] {
            assert!(!matches_top(x))
        }
    }
}

// The label animation scales about (95,13). Both placement and aspect
// fitting have to recognize the entire label, including the entrance.
pub fn action_matrix(vs: &zakuro_gpu::shader::ShaderUnit) -> bool {
    let [sx, _, _, tx] = vs.float_uniforms[1];
    let [_, sy, _, ty] = vs.float_uniforms[0];
    (-0.0056..=-0.0043).contains(&sx)
        && (tx + 95. * sx).abs() < 0.00001
        && (ty + 13. * sy + 77. / 120.).abs() < 0.00001
        && (sy * 120. - sx * 200.).abs() < 0.00001
}

// IV's turn ribbon is pinned to the upper right. It shares the guest
// sprite basis with Apocalypse but has different artwork and UVs.
pub fn sprites(
    inverse: f32,
    regs: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) {
    use ::mido::sprites::{fit, scale_about};
    use zakuro_gpu::registers::{REG_TEXTURE0_DIMENSIONS, REG_TEXTURE0_FORMAT, REG_TEXTURE_CONFIG};
    if vertices.len() != 4 || vs.float_uniforms[3] != [0., 0., 0., 1.] {
        return;
    }
    let m = &vs.float_uniforms[..];
    // observe_battle has already moved the title to x=272. Fit its
    // fill, caps, skill icon and glyphs about the new centre.
    if action_matrix(vs) {
        scale_about(m, vertices, [-72. / 200., 0.], [inverse, 1.]);
        return;
    }
    if regs[REG_TEXTURE_CONFIG] & 1 == 0 {
        return;
    }
    let [x, y, z, _] = vertices[0][0];
    let [r, b, ..] = vertices[3][0];
    let sheet = regs[REG_TEXTURE0_DIMENSIONS];
    let format = regs[REG_TEXTURE0_FORMAT] & 15;
    let ribbon = z == 245. / 256. && [x, y, r, b] == [357., -8., 421., 56.];
    let icon = z == 254. / 256. && x == -r && y == -b && x == y;
    if format == 13
        && ((sheet == 0x0100_0100 && (ribbon || (icon && matches!(x, -8. | -14. | -16.))))
            || (sheet == 0x0080_0080 && icon && matches!(x, -21. | -32.)))
    {
        let kx = inverse.min(1.);
        scale_about(m, vertices, [-1., 1.], [kx, kx / inverse]);
        return;
    }
    fit(inverse, regs, vs, vertices);
}

// The status page draws its black navigation band, arrows and page dots
// *behind* the portrait. Drop only those transient quads. Cropping the
// completed picture would also remove the lower edge of the portrait.
pub fn sheet_footer(
    _: f32,
    regs: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) {
    use zakuro_gpu::registers::{REG_TEXTURE0_DIMENSIONS, REG_TEXTURE_CONFIG};
    if vertices.len() == 4 && vs.float_uniforms[1] == [-0.005, 0., 0., 1.] {
        cover_scene(vertices, 127.);
    }
    if vertices.len() != 4
        || regs[REG_TEXTURE_CONFIG] & 1 == 0
        || regs[REG_TEXTURE0_DIMENSIONS] != 0x01000100
        || vs.float_uniforms[1] != [-0.005, 0., 0., 1.]
    {
        return;
    }
    let [x, y, z, _] = vertices[0][0];
    let [right, bottom, _, _] = vertices[3][0];
    let [u, v, ..] = vertices[0][2];
    if footer_sprite([x, y, right, bottom], z, [u * 256., v * 256.]) {
        if right - x == 444. && keep_band(vertices) {
            return;
        }
        for vertex in vertices {
            vertex[0][0] = x;
        }
    }
}

// The white over the scene ends behind the name's band and the navigation
// band. With the latter gone, and nothing over its top, it covers all of it.
fn cover_scene(vertices: &mut [[zakuro_gpu::shader::Vec4; 16]], depth: f32) {
    let [x, y, z, _] = vertices[0][0];
    let [right, bottom, ..] = vertices[3][0];
    if z != depth / 256. || right - x != 444. || (y, bottom) != (33., 219.) {
        return;
    }
    let framed = foot_band();
    for vertex in vertices {
        vertex[0][1] = match (vertex[0][1] == y, framed) {
            (true, None) => -4.,
            (false, None) => 244.,
            (true, Some(_)) => y,
            (false, Some([top, _])) => top,
        };
    }
}

thread_local! {
    /// How high the screen is, while the page on it has the game's own band
    /// along its foot, with the keys on it.
    static FRAMED: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
}

pub fn frame(high: Option<i32>) {
    FRAMED.set(high.map(|h| h as f32));
}

/// From where to where that band is. On a taller screen it goes up to the
/// canvas, for its keys.
fn foot_band() -> Option<[f32; 2]> {
    use crate::ui::{BAND, BAND_PICTURE};
    let high = FRAMED.get()?;
    let at = |y: i32| (y as f32 - (720. - high) * 0.5) * 240. / high;
    Some([at(BAND[0]), at(BAND[0] + BAND_PICTURE)])
}

/// The band itself, if there is one. Its arrows and dots go: what they say is
/// on the keys.
fn keep_band(vertices: &mut [[zakuro_gpu::shader::Vec4; 16]]) -> bool {
    let Some([top, end]) = foot_band() else {
        return false;
    };
    let y = vertices[0][0][1];
    for vertex in vertices {
        vertex[0][1] = if vertex[0][1] == y { top } else { end };
    }
    true
}

// The level's plate and the row of affinities each end in a clear texel, and
// the next picture of the sheet starts right behind it. Away from their own
// size some of that would show as a line.
fn trim_plate(vertices: &mut [[zakuro_gpu::shader::Vec4; 16]]) {
    trim(vertices, [62., 0., 138., 17.]);
    trim(vertices, [102., 70., 256., 102.]);
}

fn trim(vertices: &mut [[zakuro_gpu::shader::Vec4; 16]], picture: [f32; 4]) {
    let [u, v, ..] = vertices[0][2].map(|v| v * 256.);
    let [edge, end, ..] = vertices[3][2].map(|v| v * 256.);
    if [u, v, edge, end] != picture {
        return;
    }
    let right = vertices[3][0][0];
    let texel = (right - vertices[0][0][0]) / (edge - u);
    for vertex in vertices.iter_mut().filter(|v| v[0][0] == right) {
        vertex[0][0] -= texel;
        vertex[2][0] -= 1. / 256.;
    }
}

fn footer_sprite(bounds: [f32; 4], z: f32, uv: [f32; 2]) -> bool {
    // The Skills tab adds five empty comparison cells behind the
    // portrait. The smith and registration comparisons keep these cells.
    if z == 40. / 256. && uv == [9., 21.] {
        if let [181., 118. | 134. | 150. | 166. | 182., 216., end] = bounds {
            return end == bounds[1] + 14.;
        }
    }
    if z != 127. / 256. {
        return false;
    }
    // During battle roster dismissal the pager translates by 120
    // guest pixels per draw. Test its local bounds, including the first
    // moving frame still submitted under the profile transform.
    let [x, y, right, bottom] = bounds;
    [0., 120., 240., 360., 480.].into_iter().any(|shift| {
        match ([x + shift, y, right + shift, bottom], uv) {
            ([-22., 219., 422., 235.], [0., 24.])
            | ([16., 222., 32., 230.], [26., 0.])
            | ([368., 222., 384., 230.], [44., 0.])
            | ([36., 222., 60., 231.], [8., 11.])
            | ([340., 222., 364., 231.], [34., 11.]) => true,
            ([x, 222., r, 231.], [8., 0.]) => r - x == 9.,
            ([x, 224., r, 229.], [19., 0.]) => r - x == 5.,
            _ => false,
        }
    })
}

#[test]
fn translated_pager_only_matches_the_status_strip() {
    let z = 127. / 256.;
    for offset in [120., 240., 360., 480.] {
        for (x, y, w, h, uv) in [
            (-22., 219., 444., 16., [0., 24.]),
            (340., 222., 24., 9., [34., 11.]),
            (368., 222., 16., 8., [44., 0.]),
        ] {
            let rect = [x - offset, y, x + w - offset, y + h];
            assert!(footer_sprite(rect, z, uv));
            assert!(!footer_sprite(rect, 125. / 256., uv));
            assert!(!footer_sprite(rect, z, [0., 0.]));
        }
    }
}

#[test]
fn keep_portrait_and_other_screens_in_the_same_band() {
    let z = 127. / 256.;
    let rect = [-22., 219., 422., 235.];
    for y in [118., 134., 150., 166., 182.] {
        let cell = [181., y, 216., y + 14.];
        assert!(footer_sprite(cell, 40. / 256., [9., 21.]));
        assert!(!footer_sprite(cell, z, [9., 21.]));
        assert!(!footer_sprite(cell, 40. / 256., [10., 21.]));
    }
    assert!(footer_sprite(rect, z, [0., 24.]));
    assert!(!footer_sprite(rect, 255. / 256., [0., 24.]));
    assert!(!footer_sprite([191., 222., 200., 231.], z, [2., 10.]));
    assert!(footer_sprite([191., 222., 200., 231.], z, [8., 0.]));
}

// The fitting room shares the status bars with profiles, but the narrow
// column at x181..216 carries live deltas. Leave it attached to each stat.
// The 3D actor, scenery and money/name band use the full surface.
pub fn outfit<const GEAR: bool>(
    aspect: f32,
    regs: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) {
    use zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS;
    if vertices.len() != 4 || vs.float_uniforms[1] != [-0.005, 0., 0., 1.] {
        return;
    }
    crate::ui::bars::drawn();
    let [x, y, z, _] = vertices[0][0];
    // Equip's sheet and keys take the place of the navigation band. The
    // cells beside the stats are not the empty ones of a profile.
    if GEAR && z != 40. / 256. {
        sheet_footer(1., regs, vs, vertices);
        // Behind the wearer's model these two lie deeper, and before that
        // the band slides in.
        cover_scene(vertices, 255.);
        let [u, v, ..] = vertices[0][2];
        let deep = z == 127. / 256. || z == 255. / 256.;
        if deep && vertices[3][0][0] - x == 444. && [u, v * 256.] == [0., 24.] {
            if !keep_band(vertices) {
                vertices.iter_mut().for_each(|a| a[0][0] = x);
            }
            return;
        }
    }
    let [right, bottom, ..] = vertices[3][0];
    let dim = regs[REG_TEXTURE0_DIMENSIONS];
    // Current equipment uses the same depth and textures as the status
    // bars. Its seven row backgrounds start at x221, beyond the rightmost
    // comparison delta (x216). Keep them with their native labels.
    if x >= 221. || !attribute_quad(x, y, right, bottom, z, dim) {
        return;
    }
    position_bars(aspect, vertices, Beside::Fitting);
    hand_over(aspect, regs, vertices);
}

fn attribute_quad(x: f32, y: f32, right: f32, bottom: f32, z: f32, dim: u32) -> bool {
    x < right
        && y >= 36.
        && bottom <= 218.
        // What a skill would take from a gauge blinks just above it, at 34.
        && matches!(z * 256., 34. | 35. | 40.)
        && matches!(dim, 0x00400020 | 0x00400040 | 0x01000100)
}

// The art can span several textures and tiles, about a single origin. A tile
// that ends inside the atlas has another one right behind it, and a sample
// that falls on its end would read that one: a line along the join. Make
// those ends exclusive.
fn portrait(aspect: f32, vertices: &mut [[zakuro_gpu::shader::Vec4; 16]]) {
    let ends = vertices[3][2];
    for v in vertices {
        for side in 0..2 {
            if ends[side] > 0. && ends[side] < 1. && v[2][side] == ends[side] {
                v[2][side] = ends[side] - TILE_END;
            }
        }
        v[0][0] = 400. + (v[0][0] - 400.) * BASE / aspect;
    }
}

/// A 32nd of a texel: more than the rounding, and less than can be seen.
const TILE_END: f32 = 1. / 8192.;

// Transform the individual profile primitives before blending. Angel's
// left wing starts at x124, under the name and the HP/MP and affinity
// strips. No rectangle cut out of the finished frame can move those
// strips independently.
pub fn profile<const BOOK: bool>(
    aspect: f32,
    regs: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) {
    use zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS;
    if vertices.len() != 4 || vs.float_uniforms[1] != [-0.005, 0., 0., 1.] {
        return;
    }
    crate::ui::bars::drawn();
    let [x, y, z, _] = vertices[0][0];
    // Registration draws the signed stat comparisons against a black
    // plate on top of the portrait. Old entries omit it themselves.
    if !BOOK || z != 40. / 256. {
        sheet_footer(1., regs, vs, vertices);
    }
    let [right, bottom, ..] = vertices[3][0];
    let dim = regs[REG_TEXTURE0_DIMENSIONS];

    if z == 125. / 256. && dim == 0x01000100 {
        // The Result chevrons share the portrait depth and texture size.
        // Keep both next to their caption while its header slides in.
        let [u, v, ..] = vertices[0][2];
        if right - x == 7. && bottom - y == 10. && v * 256. == 90. && matches!(u * 256., 1. | 8.) {
            return;
        }
        portrait(aspect, vertices);
        return;
    }
    if !attribute_quad(x, y, right, bottom, z, dim) {
        return;
    }
    position_bars(aspect, vertices, Beside::Sheet);
    hand_over(aspect, regs, vertices);
}

/// A demon's page after its level went up. The message covers the last of its
/// five stats, so they stand beside the gauges, with the skills below them.
pub fn lesson(
    aspect: f32,
    regs: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) {
    use zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS;
    if vertices.len() != 4 || vs.float_uniforms[1] != [-0.005, 0., 0., 1.] {
        return;
    }
    crate::ui::bars::drawn();
    let [x, y, z, _] = vertices[0][0];
    let [right, bottom, ..] = vertices[3][0];
    let dim = regs[REG_TEXTURE0_DIMENSIONS];
    if z == 125. / 256. {
        portrait(aspect, vertices);
    } else if attribute_quad(x, y, right, bottom, z, dim) {
        position_bars(aspect, vertices, Beside::Lesson);
        hand_over(aspect, regs, vertices);
    }
}

thread_local! {
    /// How far the plates of a new level are gathered in the middle.
    static GATHERED: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
}

thread_local! {
    /// How far the plates of a demon are back where the game has them.
    static SPREAD: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
}

pub fn spread(part: f32) {
    SPREAD.set(part);
}

/// Their size there. The question whether to delete the demon would cover the
/// last stat of the game's own page.
const SPREAD_SIZE: f32 = 0.88;

/// The stats first drop from beside the gauges, and then both grow. The other
/// way around they would cross each other.
fn spread_out(
    part: f32,
    stats: bool,
    [left, dy, sx, sy]: [f32; 4],
    own: f32,
    h: f32,
) -> (f32, f32, f32, f32) {
    let smooth = |v: f32| {
        let v = v.clamp(0., 1.);
        v * v * (3. - 2. * v)
    };
    let (drop, grow) = (smooth(part / 0.45), smooth((part - 0.35) / 0.65));
    let mix = |from: f32, to: f32, part: f32| from + (to - from) * part;
    (
        mix(left, 0., grow),
        mix(dy, own, if stats { drop } else { grow }),
        mix(sx, 3.2 * SPREAD_SIZE, grow),
        mix(sy, h / 240. * SPREAD_SIZE, grow),
    )
}

pub fn gather(part: f32) {
    GATHERED.set(part);
}

/// Flynn's page while points are given out. The cursor and the clicks are on
/// the canvas, which is the middle of a wide screen, so his plates go there
/// and get their own width back. No other screen changes any of it.
pub fn level(
    aspect: f32,
    _: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) {
    let part = GATHERED.get();
    let wide = crate::ui::extent(aspect).0 as f32;
    if part <= 0. || wide <= 1280. || vertices.len() != 4 {
        return;
    }
    let depth = vertices[0][0][2] * 256.;
    if vs.float_uniforms[1] != [-0.005, 0., 0., 1.] || !matches!(depth, 40. | 34. | 35.) {
        return;
    }
    trim_plate(vertices);
    // So does the end of the plate with the experience he needs.
    trim(vertices, [132., 17., 138., 34.]);
    for v in vertices {
        let x = &mut v[0][0];
        let middle = (*x * 3.2 + (wide - 1280.) / 2.) * 400. / wide;
        *x += (middle - *x) * part;
    }
}

// Leave a quad of the bars to the canvas, if it takes it.
fn hand_over(aspect: f32, regs: &[u32], vertices: &mut [[zakuro_gpu::shader::Vec4; 16]]) {
    use zakuro_gpu::registers::{REG_TEXTURE0_DIMENSIONS, REG_TEXTURE_CONFIG};
    let dim = regs[REG_TEXTURE0_DIMENSIONS];
    let textured = regs[REG_TEXTURE_CONFIG] & 1 != 0;
    // One is what the color behind it counts then.
    let blend = regs.get(zakuro_gpu::registers::REG_BLEND_FUNC);
    let adds = blend.is_some_and(|b| b >> 20 & 15 == 1);
    if crate::ui::bars::take(|| {
        let piece = bar_piece(aspect, dim, textured, vertices)?;
        Some(crate::ui::bars::Piece { adds, ..piece })
    }) {
        let corner = vertices[0][0];
        vertices.iter_mut().for_each(|v| v[0] = corner);
    }
}

// The same quad on the canvas of host controls, in the middle of the screen.
fn bar_piece(
    aspect: f32,
    dim: u32,
    textured: bool,
    vertices: &[[zakuro_gpu::shader::Vec4; 16]],
) -> Option<crate::ui::bars::Piece> {
    let (w, h) = crate::ui::extent(aspect);
    let (w, h) = (w as f32, h as f32);
    let place = |v: usize| {
        let [x, y, ..] = vertices[v][0];
        [
            x * w / 400. - (w - 1280.) / 2.,
            y * h / 240. - (h - 720.) / 2.,
        ]
    };
    let ([l, t], [r, b]) = (place(0), place(3));
    let from = if textured {
        let size = [dim >> 16, dim & 0xffff].map(|v| v as f32);
        let texel = |v: usize| [vertices[v][2][0] * size[0], vertices[v][2][1] * size[1]];
        let ([u, v], [edge, end]) = (texel(0), texel(3));
        // Nothing here is mirrored.
        if edge <= u || end <= v {
            return None;
        }
        Some((crate::ui::bars::sheet_of(dim, edge - u)?, [u, v, edge, end]))
    } else {
        None
    };
    Some(crate::ui::bars::Piece {
        area: [l, t, r, b],
        from,
        colors: std::array::from_fn(|i| vertices[i][1]),
        adds: false,
    })
}

// Logical coordinates share the same 1280 x 720 safe area as the ledger.
// Leave the native name band or Macca total above both groups even when
// the top of the viewport lies outside that safe area on a taller display.
/// What the stats and gauges stand above.
#[derive(Clone, Copy, PartialEq)]
enum Beside {
    Sheet,
    Fitting,
    Lesson,
}

fn position_bars(aspect: f32, vertices: &mut [[zakuro_gpu::shader::Vec4; 16]], place: Beside) {
    let comparison = place == Beside::Fitting;
    let (w, h) = crate::ui::extent(aspect);
    let lesson = crate::ui::lesson_sheet(h as i32);
    let (w, h) = (w as f32, h as f32);
    let top = (720. - h) * 0.5;
    let (line, weapon_y, end, vitals_w, stats_w, stats_x, stats_src) = if place == Beside::Lesson {
        // Up to the portrait, with the change of each stat behind it.
        let end = lesson[1] as f32 - 4.;
        let wide = lesson[2] as f32;
        (36., end + 2., end, 336., wide - 350., 342., 238.)
    } else if comparison {
        // The fitting list and the native preview end at x690. Leave the
        // adjacent Current equipment overlay and the model in guest space.
        (
            38.,
            229.,
            crate::shop::FITTING_TOP as f32 - 4.,
            336.,
            348.,
            342.,
            238.,
        )
    } else {
        (35., 192., 214., 266., 252., 268., 202.)
    };
    let start = top + h * line / 240.;
    trim_plate(vertices);
    let y = vertices[0][0][1];
    // IV slides the five rows in from off screen at different speeds.
    // Moving the rows beside the vitals also moves their left clip edge.
    // Trim the sprite and its UV together, including the separate digits.
    if (115. ..199.).contains(&y) && vertices[0][0][0] < -22. {
        let x = vertices[0][0][0];
        let right = vertices[3][0][0];
        if right <= -22. {
            for v in vertices {
                v[0][0] = x;
            }
            return;
        }
        let u = vertices[0][2][0];
        let clip_u = u + (vertices[3][2][0] - u) * (-22. - x) / (right - x);
        for v in vertices.iter_mut().filter(|v| v[0][0] == x) {
            v[0][0] = -22.;
            v[2][0] = clip_u;
        }
    }
    // The gun and sword ratings sit under HP/MP. The backplates of
    // the five stat rows bleed 22 guest pixels beyond their origin.
    let (left, dy, sx, sy, origin) = if y >= 199. {
        (
            0.,
            weapon_y,
            if comparison { 1.56 } else { 1.4 },
            if comparison { 1.70 } else { 1.25 },
            200.,
        )
    } else if y >= 115. {
        let scale = stats_w / stats_src;
        (
            stats_x + 22. * scale,
            start,
            scale,
            (end - start) / 81.,
            115.,
        )
    } else {
        (
            0.,
            start,
            vitals_w / 190.,
            (weapon_y - 2. - start) / 79.,
            36.,
        )
    };
    let (left, dy, sx, sy) = if place == Beside::Sheet {
        let own = top + h * (36. + (origin - 36.) * SPREAD_SIZE) / 240.;
        spread_out(SPREAD.get(), origin == 115., [left, dy, sx, sy], own, h)
    } else {
        (left, dy, sx, sy)
    };
    for v in vertices {
        let p = &mut v[0];
        p[0] = (left + p[0] * sx + (w - 1280.) * 0.5) * 400. / w;
        p[1] = (dy + (p[1] - origin) * sy - top) * 240. / h;
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;
    use zakuro_gpu::{
        registers::{REG_TEXTURE0_DIMENSIONS, REG_TEXTURE_CONFIG},
        shader::ShaderUnit,
    };

    fn draw(aspect: f32, bounds: [f32; 4], z: f32, uv: [f32; 2], textured: bool) -> [f32; 4] {
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE_CONFIG] = u32::from(textured);
        regs[REG_TEXTURE0_DIMENSIONS] = if textured { 0x01000100 } else { 0x00400020 };
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        let mut quad = [[[0.; 4]; 16]; 4];
        let [l, t, r, b] = bounds;
        quad[0][0] = [l, t, z / 256., 1.];
        quad[0][2] = [uv[0] / 256., uv[1] / 256., 0., 1.];
        quad[3][0] = [r, b, z / 256., 1.];
        profile::<false>(aspect, &regs, &vs, &mut quad);
        [quad[0][0][0], quad[0][0][1], quad[3][0][0], quad[3][0][1]]
    }

    #[test]
    fn the_plates_never_cross_on_their_way() {
        for aspect in [TALL, WIDE, ULTRA] {
            for step in 0..=24 {
                spread(step as f32 / 24.);
                let at = |b, uv| draw(aspect, b, 40., uv, true);
                let icons = at([0., 84., 170., 112.], [102., 70.]);
                let gauge = at([100., 60., 190., 76.], [0., 0.]);
                let first = at([-22., 115., 180., 131.], [0., 0.]);
                let last = at([-22., 179., 180., 195.], [0., 0.]);
                for [_, _, right, bottom] in [icons, gauge] {
                    assert!(first[0] >= right || first[1] >= bottom, "{aspect} {step}");
                }
                // The question begins at 180.
                assert!(last[3] < 179., "{aspect} {step} {last:?}");
            }
            spread(0.);
        }
    }

    #[test]
    fn a_framed_page_keeps_the_games_band_without_its_arrows() {
        let (top, tall) = (crate::ui::BAND[0], crate::ui::BAND_PICTURE);
        for (aspect, high) in [(TALL, 800), (WIDE, 720), (ULTRA, 720)] {
            frame(Some(high));
            let canvas = |y: f32| y * high as f32 / 240. - (high - 720) as f32 / 2.;
            let near = |a: f32, b: i32| (a - b as f32).abs() < 0.01;
            let band = draw(aspect, [-22., 219., 422., 235.], 127., [0., 24.], true);
            assert_eq!([band[0], band[2]], [-22., 422.]);
            assert!(near(canvas(band[1]), top) && near(canvas(band[3]), top + tall));
            // The white ends there, and behind the one with the name.
            let white = draw(aspect, [-22., 33., 422., 219.], 127., [0., 0.], false);
            assert_eq!([white[1], white[3]], [33., band[1]]);
            let arrow = draw(aspect, [16., 222., 32., 230.], 127., [26., 0.], true);
            assert_eq!(arrow[0], arrow[2]);
        }
        frame(None);
        let gone = draw(WIDE, [-22., 219., 422., 235.], 127., [0., 24.], true);
        assert_eq!(gone[0], gone[2]);
    }

    #[test]
    fn the_white_covers_the_whole_scene_and_nothing_else_moves() {
        for shift in [0., 120.] {
            let white = [-22. - shift, 33., 422. - shift, 219.];
            let [x, top, right, end] = draw(WIDE, white, 127., [0., 0.], false);
            assert_eq!([x, right], [white[0], white[2]]);
            assert!(top <= 0. && end >= 240.);
        }
        for (bounds, z) in [
            ([-22., 11., 422., 35.], 127.),
            ([-25., 0., 425., 240.], 245.),
            ([-22., 33., 422., 219.], 125.),
            ([-22., 33., 422., 57.], 127.),
        ] {
            assert_eq!(draw(WIDE, bounds, z, [0., 0.], false), bounds);
        }
    }

    #[test]
    fn equip_has_no_navigation_band_and_white_to_the_edges() {
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE_CONFIG] = 1;
        regs[REG_TEXTURE0_DIMENSIONS] = 0x01000100;
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        let quad = |[l, t, r, b]: [f32; 4], z: f32, v: f32| {
            let mut quad = [[[0.; 4]; 16]; 4];
            for (i, a) in quad.iter_mut().enumerate() {
                let (x, y) = ([l, r][i & 1], [t, b][i >> 1]);
                a[0] = [x, y, z / 256., 1.];
                a[2] = [0., v / 256., 0., 1.];
            }
            quad
        };
        for z in [127., 255.] {
            for top in [180., 219.] {
                let mut band = quad([-22., top, 422., top + 16.], z, 24.);
                outfit::<true>(WIDE, &regs, &vs, &mut band);
                assert_eq!(band[0][0][0], band[3][0][0]);
            }
            let mut name = quad([-22., 11., 422., 35.], z, 0.);
            let before = name;
            outfit::<true>(WIDE, &regs, &vs, &mut name);
            assert_eq!(name, before);
            let mut white = quad([-22., 33., 422., 219.], z, 0.);
            outfit::<true>(WIDE, &regs, &vs, &mut white);
            assert!(white[0][0][1] <= 0. && white[3][0][1] >= 240.);
        }
        // The fitting room keeps both.
        let mut band = quad([-22., 219., 422., 235.], 255., 24.);
        let before = band;
        outfit::<false>(WIDE, &regs, &vs, &mut band);
        assert_eq!(band, before);
    }

    #[test]
    fn plates_end_before_the_next_picture() {
        for (area, uv) in [
            ([-22., 38., 54., 55.], [62., 0., 138., 17.]),
            ([9., 83., 163., 115.], [102., 70., 256., 102.]),
            ([5., 64., 97., 82.], [0., 71., 92., 89.]),
        ] {
            let mut quad = [[[0.; 4]; 16]; 4];
            for (i, a) in quad.iter_mut().enumerate() {
                let (h, v) = (2 * (i & 1), 1 + (i & 2));
                a[0] = [area[h], area[v], 40. / 256., 1.];
                a[2] = [uv[h] / 256., uv[v] / 256., 0., 1.];
            }
            let before = quad;
            trim_plate(&mut quad);
            let cut = if uv[0] == 0. { 0. } else { 1. };
            for (a, b) in before.iter().zip(quad) {
                let cut = if a[0][0] == area[2] { cut } else { 0. };
                assert_eq!(b[0], [a[0][0] - cut, a[0][1], a[0][2], 1.]);
                assert_eq!(b[2][0], a[2][0] - cut / 256.);
            }
        }
    }

    #[test]
    fn what_a_skill_takes_blinks_on_its_gauge() {
        for aspect in [TALL, WIDE, ULTRA] {
            let bar = [171., 75., 184., 79.];
            let [gauge, blink] = [35., 34.].map(|z| draw(aspect, bar, z, [230., 39.], true));
            assert_eq!(gauge, blink);
            assert_ne!(blink, bar);
        }
    }

    #[test]
    fn result_arrows_stay_with_caption_and_wing_tiles_stay_together() {
        for aspect in [TALL, WIDE, ULTRA] {
            for (x, u) in [(17., 1.), (80., 8.)] {
                let a = [x, 1., x + 7., 11.];
                assert_eq!(draw(aspect, a, 125., [u, 90.], true), a);
            }
            let wing = draw(aspect, [124., -12., 156., 38.], 125., [0., 206.], true);
            let arm = draw(aspect, [156., -12., 212., 194.], 125., [0., 0.], true);
            let body = draw(aspect, [212., -12., 412., 244.], 125., [56., 0.], true);
            assert_eq!(wing[2], arm[0]);
            assert_eq!(arm[2], body[0]);
            assert!(((body[2] - wing[0]) * aspect - 288. * BASE).abs() < 0.001);
        }
    }

    #[test]
    fn packed_wing_excludes_the_next_texel_without_moving_the_join() {
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE_CONFIG] = 1;
        regs[REG_TEXTURE0_DIMENSIONS] = 0x01000100;
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        for (x, y, w, h, u, v) in [
            (124., -12., 32., 50., 0., 206.),
            (156., -12., 56., 206., 0., 0.),
            // Lham Dearg's hand, and the empty column of his body behind it.
            (131., 60., 27., 79., 24., 0.),
            (144., -16., 256., 256., 0., 0.),
        ] {
            let mut quad = [[[0.; 4]; 16]; 4];
            for (n, a) in quad.iter_mut().enumerate() {
                let dx = if n & 1 != 0 { w } else { 0. };
                let dy = if n & 2 != 0 { h } else { 0. };
                a[0] = [x + dx, y + dy, 125. / 256., 1.];
                a[2] = [(u + dx) / 256., (v + dy) / 256., 0., 1.];
            }
            let original = quad;
            profile::<false>(WIDE, &regs, &vs, &mut quad);
            for (mut before, after) in original.into_iter().zip(quad) {
                before[0][0] = 400. + (before[0][0] - 400.) * BASE / WIDE;
                for (side, end) in [(u + w) / 256., (v + h) / 256.].into_iter().enumerate() {
                    if end < 1. && before[2][side] == end {
                        assert_eq!((after[2][side] * 256.).floor(), end * 256. - 1.);
                        before[2][side] -= TILE_END;
                    }
                }
                assert_eq!(before, after);
            }
        }
    }

    #[test]
    fn registration_keeps_the_native_backing_behind_stat_signs_and_digits() {
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE_CONFIG] = 1;
        regs[REG_TEXTURE0_DIMENSIONS] = 0x01000100;
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        for aspect in [TALL, WIDE, ULTRA] {
            for y in [118., 134., 150., 166., 182.] {
                let mut plate = [[[0.; 4]; 16]; 4];
                plate[0][0] = [181., y, 40. / 256., 1.];
                plate[3][0] = [216., y + 14., 40. / 256., 1.];
                plate[0][2] = [9. / 256., 21. / 256., 0., 1.];
                let mut empty = plate;
                profile::<false>(aspect, &regs, &vs, &mut empty);
                assert_eq!(empty[0][0][0], empty[3][0][0]);
                profile::<true>(aspect, &regs, &vs, &mut plate);
                let digits = draw(aspect, [183., y + 1., 215., y + 13.], 35., [0., 0.], false);
                assert!(plate[0][0][0] < digits[0] && digits[2] < plate[3][0][0]);
                assert!(plate[0][0][1] < digits[1] && digits[3] < plate[3][0][1]);
            }
        }
    }

    #[test]
    fn fitting_leaves_current_equipment_rows_with_their_text() {
        let mut regs = [0; 0x100];
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        for aspect in [TALL, WIDE, ULTRA] {
            for (x, y, h, dim) in [
                (221., 84., 15., 0x01000100),
                (222., 115., 1., 0x01000100),
                (222., 137., 10., 0x00400020),
                (221., 196., 15., 0x01000100),
            ] {
                regs[REG_TEXTURE0_DIMENSIONS] = dim;
                let mut quad = [[[0.; 4]; 16]; 4];
                quad[0][0] = [x, y, 35. / 256., 1.];
                quad[3][0] = [x + 169., y + h, 35. / 256., 1.];
                let before = quad;
                outfit::<false>(aspect, &regs, &vs, &mut quad);
                assert_eq!(quad, before);
            }
        }
    }

    #[test]
    fn fitting_keeps_the_delta_column_below_the_receipt_and_above_the_ledger() {
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE_CONFIG] = 1;
        regs[REG_TEXTURE0_DIMENSIONS] = 0x01000100;
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        for aspect in [TALL, WIDE, ULTRA] {
            let (w, h) = crate::ui::extent(aspect);
            for y in [118., 134., 150., 166., 182.] {
                let mut quad = [[[0.; 4]; 16]; 4];
                quad[0][0] = [181., y, 40. / 256., 1.];
                quad[3][0] = [216., y + 14., 40. / 256., 1.];
                quad[0][2] = [9. / 256., 21. / 256., 0., 1.];
                outfit::<false>(aspect, &regs, &vs, &mut quad);
                let [l, t, ..] = quad[0][0];
                let [r, b, ..] = quad[3][0];
                assert!(t >= 38. && b > t);
                assert!((r - l) * w as f32 / 400. > 50.);
                assert!(
                    b * h as f32 / 240. + (720. - h as f32) * 0.5 < crate::shop::FITTING_TOP as f32
                );
            }
            let mut weapons = [[[0.; 4]; 16]; 4];
            weapons[0][0] = [0., 199., 40. / 256., 1.];
            weapons[3][0] = [216., 218., 40. / 256., 1.];
            outfit::<false>(aspect, &regs, &vs, &mut weapons);
            let [r, b, ..] = weapons[3][0];
            assert!(r * w as f32 / 400. - (w as f32 - 1280.) * 0.5 < 342.);
            assert!(
                b * h as f32 / 240. + (720. - h as f32) * 0.5 < crate::shop::FITTING_TOP as f32
            );
        }
    }

    #[test]
    fn staggered_stat_rows_reveal_only_inside_the_comparison_column() {
        for aspect in [TALL, WIDE, ULTRA] {
            let (w, _) = crate::ui::extent(aspect);
            for (x, right) in [(-342., -140.), (-87., 115.), (-22., 180.)] {
                let mut quad = [[[0.; 4]; 16]; 4];
                for (i, v) in quad.iter_mut().enumerate() {
                    let left = i % 2 == 0;
                    v[0] = [
                        if left { x } else { right },
                        115. + (i / 2 * 17) as f32,
                        40. / 256.,
                        1.,
                    ];
                    v[2][0] = if left { 8. / 256. } else { 210. / 256. };
                }
                position_bars(aspect, &mut quad, Beside::Fitting);
                if right <= -22. {
                    assert_eq!(quad[0][0][0], quad[3][0][0]);
                    continue;
                }
                let left = quad[0][0][0] * w as f32 / 400. - (w as f32 - 1280.) * 0.5;
                assert!((left - 342.).abs() < 0.01);
                assert_eq!(quad[0][2][0] * 256., 8. - 22. - x);
                assert_eq!(quad[2][2][0], quad[0][2][0]);
                assert_eq!(quad[3][2][0] * 256., 210.);
            }
        }
    }
    #[test]
    fn a_demons_new_stats_all_stand_between_its_name_and_its_skills() {
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE_CONFIG] = 1;
        regs[REG_TEXTURE0_DIMENSIONS] = 0x01000100;
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        for aspect in [1.6, TALL, WIDE, ULTRA] {
            let (w, h) = crate::ui::extent(aspect);
            let (w, h) = (w as f32, h as f32);
            let [_, sheet, wide, tall] = crate::ui::lesson_sheet(h as i32);
            let name = (720. - h) / 2. + h * 35. / 240.;
            // The box with the message begins at this line.
            assert!((sheet + tall) as f32 <= (720. - h) / 2. + h * 0.75 + 0.5);
            let place = |[x, y, r, b]: [f32; 4]| {
                let mut quad = [[[0.; 4]; 16]; 4];
                for (i, v) in quad.iter_mut().enumerate() {
                    let [x, y] = [[x, r][i % 2], [y, b][i / 2]];
                    v[0] = [x, y, 40. / 256., 1.];
                }
                lesson(aspect, &regs, &vs, &mut quad);
                let at = |i: usize| {
                    [
                        quad[i][0][0] * w / 400. - (w - 1280.) / 2.,
                        quad[i][0][1] * h / 240. - (h - 720.) / 2.,
                    ]
                };
                [at(0), at(3)]
            };
            let affinities = place([8., 83., 162., 115.]);
            let mut above = name;
            for y in [115., 131., 147., 163., 179.] {
                let [[l, t], [_, b]] = place([-22., y, 180., y + 17.]);
                assert!(l >= affinities[1][0] && t >= above, "{aspect} {y}");
                above = b - 2.;
                let [_, [change, _]] = place([181., y, 216., y + 14.]);
                assert!(change <= wide as f32, "{aspect} {change}");
            }
            assert!(above + 2. <= sheet as f32 && affinities[1][1] <= sheet as f32);
        }
    }
    #[test]
    fn a_new_level_is_where_its_cursor_is_on_every_screen() {
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        for aspect in [1.6, TALL, WIDE, ULTRA] {
            let place = |part: f32, z: f32| {
                gather(part);
                let mut quad = [[[0.; 4]; 16]; 4];
                for (i, v) in quad.iter_mut().enumerate() {
                    v[0] = [[48., 180.][i % 2], [115., 132.][i / 2], z / 256., 1.];
                }
                level(aspect, &[], &vs, &mut quad);
                [quad[0][0][0], quad[3][0][0]]
            };
            assert_eq!(place(0., 40.), [48., 180.]);
            assert_eq!(place(1., 125.), [48., 180.]);
            let w = crate::ui::extent(aspect).0 as f32;
            for (x, own) in place(1., 40.).into_iter().zip([48., 180.]) {
                let on_canvas = x * w / 400. - (w - 1280.) / 2.;
                assert!((on_canvas - own * 3.2).abs() < 0.01, "{aspect} {on_canvas}");
            }
        }
        gather(0.);
    }

    #[test]
    fn stat_plate_clears_mp_and_contains_untextured_fill() {
        for aspect in [TALL, WIDE, ULTRA] {
            let mp = draw(aspect, [98., 64., 190., 82.], 40., [0., 71.], true);
            let plate = draw(aspect, [-22., 179., 180., 196.], 40., [8., 35.], true);
            let fill = draw(aspect, [68., 184., 73., 189.], 35., [0., 0.], false);
            assert!(mp[2] < plate[0]);
            assert!(
                plate[0] < fill[0]
                    && plate[1] < fill[1]
                    && plate[2] > fill[2]
                    && plate[3] > fill[3]
            );
            let (w, h) = crate::ui::extent(aspect);
            let right = plate[2] * w as f32 / 400. - (w as f32 - 1280.) * 0.5;
            let bottom = plate[3] * h as f32 / 240. - (h as f32 - 720.) * 0.5;
            assert!((right - 520.).abs() < 0.001 && bottom < 216.);
        }
    }
}
