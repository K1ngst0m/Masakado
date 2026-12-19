//! Change the game's perspective at camera setup and at direct matrix construction.
use zakuro_aot::{AotExecContext, OverrideFn, PluginState};
pub const BASE: f32 = 400. / 240.;
pub const TALL: f32 = 16. / 10.;
pub const WIDE: f32 = 16. / 9.;
pub const ULTRA: f32 = 21. / 9.;
pub const HOOKS: &[(u32, OverrideFn)] = &[(0x2c1ffc, camera), (0x2b761c, perspective)];

pub fn state(aspect: f32) -> PluginState {
    PluginState([aspect.to_bits() as u64, 0, 0, 0])
}

fn matches_top(aspect: f32) -> bool {
    (aspect - BASE).abs() < 0.001
}

/// The AOT entry expects the original PC, ARM state, and one live guest call.
/// Do not retain a Rust borrow while the original can call another override.
unsafe fn run(ec: *mut AotExecContext, body: *const u8, index: usize, s: usize) {
    let context = &mut *ec;
    let cpu = &mut context.ctx;
    cpu.r[15] = HOOKS[index].0;
    cpu.thumb = 0;
    if cpu.depth >= 2048 {
        cpu.exit = recomp_abi::EXIT_UNWIND;
        return;
    }
    let aspect = f32::from_bits(context.plugin_state.0[0] as u32);
    if aspect != BASE && matches_top(f32::from_bits(*cpu.vfp.add(s))) {
        *cpu.vfp.add(s) = aspect.to_bits();
        context.plugin_state.0[1 + index] = context.plugin_state.0[1 + index].wrapping_add(1);
    }
    let call: OverrideFn = std::mem::transmute(context.aot_enter_ptr);
    cpu.depth += 1;
    call(ec, body);
    (*ec).ctx.depth -= 1;
}
macro_rules! export {
    ($name:ident,$i:expr,$s:expr) => {
        #[cfg(target_arch = "x86_64")]
        unsafe extern "sysv64" fn $name(ec: *mut AotExecContext, body: *const u8) {
            run(ec, body, $i, $s)
        }
        #[cfg(target_arch = "aarch64")]
        unsafe extern "C" fn $name(ec: *mut AotExecContext, body: *const u8) {
            run(ec, body, $i, $s)
        }
    };
}
export!(camera, 0, 3);
export!(perspective, 1, 1);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn change_top_only_once() {
        assert!(matches_top(5. / 3.));
        for x in [4. / 3., TALL, WIDE, ULTRA, f32::NAN] {
            assert!(!matches_top(x))
        }
    }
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
        for vertex in vertices {
            vertex[0][0] = x;
        }
    }
}

fn footer_sprite(bounds: [f32; 4], z: f32, uv: [f32; 2]) -> bool {
    // The Skills tab adds five empty comparison cells behind the
    // portrait. On the smith screen those cells hold actual stat deltas,
    // so this predicate only runs with the profile sheet transform.
    if z == 40. / 256. && uv == [9., 21.] {
        if let [181., 118. | 134. | 150. | 166. | 182., 216., end] = bounds {
            return end == bounds[1] + 14.;
        }
    }
    if z != 127. / 256. {
        return false;
    }
    match (bounds, uv) {
        ([-22., 219., 422., 235.], [0., 24.])
        | ([16., 222., 32., 230.], [26., 0.])
        | ([368., 222., 384., 230.], [44., 0.])
        | ([36., 222., 60., 231.], [8., 11.])
        | ([340., 222., 364., 231.], [34., 11.]) => true,
        ([x, 222., r, 231.], [8., 0.]) => r - x == 9.,
        ([x, 224., r, 229.], [19., 0.]) => r - x == 5.,
        _ => false,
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

// The smith and Mido leave the Ag/Lu bars and equipment comparison
// behind translucent dialogue. Keep the band clean during speech.
// The text, its frame and the underlying model use different depths.
pub fn sheet_message(
    _: f32,
    regs: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) {
    use zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS;
    if vertices.len() != 4 || vs.float_uniforms[1] != [-0.005, 0., 0., 1.] {
        return;
    }
    sheet_footer(1., regs, vs, vertices);
    let [x, y, z, _] = vertices[0][0];
    let [r, b, ..] = vertices[3][0];
    if y >= 163.
        && b <= 218.
        && x >= -22.
        && r <= 219.
        && (z == 35. / 256. || z == 40. / 256.)
        && matches!(
            regs[REG_TEXTURE0_DIMENSIONS],
            0x00400020 | 0x00400040 | 0x01000100
        )
    {
        for vertex in vertices {
            vertex[0][0] = x;
        }
    }
}

// Transform the individual profile primitives before blending. Angel's
// left wing starts at x124, under the name and the HP/MP and affinity
// strips. No rectangle cut out of the finished frame can move those
// strips independently.
pub fn profile(
    aspect: f32,
    regs: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) {
    use zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS;
    if vertices.len() != 4 || vs.float_uniforms[1] != [-0.005, 0., 0., 1.] {
        return;
    }
    sheet_footer(1., regs, vs, vertices);
    let [x, y, z, _] = vertices[0][0];
    let [right, bottom, ..] = vertices[3][0];
    let dim = regs[REG_TEXTURE0_DIMENSIONS];

    if z == 125. / 256. && dim == 0x01000100 {
        // Use a single origin even when the art spans several textures.
        for v in vertices {
            v[0][0] = 400. + (v[0][0] - 400.) * BASE / aspect;
        }
        return;
    }
    if x >= right
        || y < 36.
        || bottom > 218.
        || !(z == 35. / 256. || z == 40. / 256.)
        || !matches!(dim, 0x00400020 | 0x00400040 | 0x01000100)
    {
        return;
    }
    let (w, h) = crate::ui::extent(aspect);
    let w = w as f32;
    let h = h as f32;
    let top = (720. - h) * 0.5;
    let start = top + h * 35. / 240.;
    // Stat bars are solid untextured quads at the same depth as the
    // numeric glyphs. The plate extends 22 source pixels off the left
    // edge, so include that bleed in its destination width.
    let (left, dy, sx, sy) = if y >= 199. {
        (0., 192., 1.4, 1.25)
    } else if y >= 115. {
        (
            268. + 22. * (252. / 202.),
            start,
            252. / 202.,
            (214. - start) / 81.,
        )
    } else {
        (0., start, 1.4, (190. - start) / 79.)
    };
    let origin = if y >= 199. {
        200.
    } else if y >= 115. {
        115.
    } else {
        36.
    };
    for v in vertices {
        let p = &mut v[0];
        p[0] = (left + p[0] * sx + (w - 1280.) * 0.5) * 400. / w;
        p[1] = (dy + (p[1] - origin) * sy - top) * 240. / h;
    }
}
