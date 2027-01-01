use crate::{projection, Options, Result};
use sha2::{Digest, Sha256};
use std::{path::Path, sync::Arc, time::Instant};
use zakuro_core::{loader, Config, System};

pub(crate) const TITLE: u64 = 0x0004_0000_000E_5C00;
pub(crate) const CODE: &str = "1f98884fe997af22e032a14c51a46c872b05b0e079a0f29e307b0e059cfaa558";
const UPDATE_CODE: &str = "30c2fde6c31bdf2c2b08c74183523118a5eec048f0e0bf48f5b46fd136c495a1";
const _: () = assert!(recomp_abi::ABI == 8);

pub fn verify(path: &Path) -> Result<()> {
    if !path.is_file() {
        return Err(format!("Game file not found: {}", path.display()).into());
    }
    let t = zakuro_fs::Title::load(path)?;
    if t.program_id() != TITLE
        || !matches!(t.ncch.product_code.as_str(), "CTR-P-AMXE" | "CTR-N-AMXE")
        || t.romfs.is_none()
    {
        return Err(
            "Expected the decrypted USA version of Shin Megami Tensei IV (CTR-P-AMXE)".into(),
        );
    }
    // A partial copy can contain the full executable and RomFS directory.
    // Trimmed cartridges can omit padding beyond the game partition.
    if t.ncch_offset() + t.ncch.romfs_offset + t.ncch.romfs_size > t.shared_image().len() as u64 {
        return Err("Incomplete game file. The RomFS extends beyond the end of the file.".into());
    }
    let code = t.code()?;
    let digest = check_code(&code, false)?;
    println!(
        "program={TITLE:016X} product={} code_sha256={digest}",
        t.ncch.product_code
    );
    Ok(())
}

pub fn check_code(code: &[u8], update: bool) -> Result<String> {
    let digest = format!("{:x}", Sha256::digest(code));
    if digest != CODE && !(update && digest == UPDATE_CODE) {
        return Err(format!("Unsupported IV code revision {digest}").into());
    }
    Ok(digest)
}

// The USA query reads the signed score at +116, then tests <= -9 and
// >= 9. Require the whole result mapping and a unique instruction boundary.
fn neutral_comparisons(code: &[u8]) -> Result<usize> {
    let mut offsets = code
        .windows(32)
        .step_by(4)
        .enumerate()
        .filter_map(|(i, b)| {
            let word = |n: usize| u32::from_le_bytes(b[n..n + 4].try_into().unwrap());
            (word(0) == 0xe1d007f4
                && word(4) == 0xe3700009
                && word(8) == 0xd3a00005
                && word(12) == 0xda000002
                && word(16) == 0xe3500009
                && word(20) == 0xa3a00004
                && word(24) == 0xb3a00001
                && word(28) == 0xe8bd8010)
                .then_some(i * 4)
        });
    match (offsets.next(), offsets.next()) {
        (Some(n), None) => Ok(n),
        _ => {
            Err("Could not identify a unique alignment query. Set neutral_limit back to 8.".into())
        }
    }
}

pub fn boot(
    o: &Options,
    active: &mut crate::packages::Active,
    clock: Option<u64>,
    shared: Option<Arc<zakuro_gpu::SharedDevice>>,
    hardware: bool,
) -> Result<System> {
    let device = if shared.is_some() {
        shared
    } else if hardware && o.interpolate {
        Some(Arc::new(zakuro_gpu::SharedDevice::new()?))
    } else {
        None
    };
    let root = active.root();
    let mut title = zakuro_fs::Title::load(&o.game)?;
    let expanded =
        crate::community::configure_title(&mut title, root.as_deref(), o.addons.update.is_some())?;
    let mut s = loader::load_title(
        title,
        Config {
            data_dir: Some(o.data.clone()),
            update: o.addons.update.clone(),
            dlc: o.addons.dlc.iter().cloned().collect(),
            mod_data_dir: root.clone(),
            base_romfs: if o.safe_mode || active.selection.failure().is_some() {
                vec![]
            } else {
                o.prefs.mods.layers(&o.data, o.prefs.movie_policy)
            },
            clock,
            resolution: if hardware { o.resolution } else { 1 },
            device,
            hardware_renderer: hardware,
            interpolate: hardware && o.interpolate,
            texture_packs: false,
            find_recompiled: false,
            ..Default::default()
        },
    )?;
    if hardware && !o.console {
        if !o.headless {
            s.gpu.prewarm_display_layers();
        }
        s.gpu.enable_anisotropy();
    }
    let t = s.title.as_ref().ok_or("Missing cartridge")?;
    if t.update().is_some() != o.addons.update.is_some()
        || s.dlc.len() != usize::from(o.addons.dlc.is_some())
    {
        return Err("Requested add-on could not be mounted.".into());
    }
    let updated = if let Some(update) = t.update() {
        check_code(&update.title.code()?, true)? == UPDATE_CODE
    } else {
        false
    };
    s.memory.text_codec = active.codec.encoding();
    // The loader maps the update first, then applies code mods. Compile that
    // same image even when there were no mods (changed == false).
    let (mut image, changed) =
        zakuro_core::mods::code(t, Some(root.as_deref().unwrap_or(&o.data)))?;
    let code = image.as_slice();
    if changed && !expanded && code.len() != t.code()?.len() {
        return Err("IV code patches must preserve the original image size".into());
    }
    let digest = format!("{:x}", Sha256::digest(code));
    if expanded && digest != crate::community::EDITION {
        return Err("Expanded code image does not match the verified edition".into());
    }
    let russian = digest == crate::packages::RUSSIAN.code;
    if updated && !russian && digest != UPDATE_CODE {
        return Err("This code mod is not verified for the USA update. Disable the code mod or remove the update.".into());
    }
    let revised = digest == UPDATE_CODE || russian;
    if ::mido::support::diagnostics::enabled() {
        ::mido::support::diagnostics::facts(&[
            ("update_mounted", updated as u64),
            ("dlc_mounted", s.dlc.len() as u64),
        ]);
        ::mido::support::backend("active-code-sha256-prefix", &digest[..16]);
    }
    if o.prefs.visual_fix != 0 && !o.console && !o.safe_mode && active.selection.failure().is_none()
    {
        // USA coordinate and pass entry points from the community fix
        // Old settings can outlive a switch to an unknown code mod.
        // Leave that image intact and allow the player to change settings.
        let edits = screen_edits(&digest, o.prefs.visual_fix);
        if edits.is_empty() {
            log::warn!(
                "Screen effects suspended for this code mod. Choose Original in Mods > Cheats."
            );
        }
        for &(offset, word) in edits {
            image[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
            if !s
                .memory
                .write32_privileged(t.exheader.text.address + offset as u32, word)
            {
                return Err("Cannot set screen effect".into());
            }
        }
        active.modified |= !edits.is_empty();
    }
    let limit = o.prefs.neutral_limit;
    if limit != 8 {
        if o.console
            || o.safe_mode
            || active.selection.failure().is_some()
            || !(digest == CODE || revised)
        {
            return Err("Use the original neutral limit for this code revision or profile".into());
        }
        let offset = neutral_comparisons(&image)?;
        let pc = t.exheader.text.address + offset as u32;
        // Keep the interpreter and the compiled image in sync. Never write the
        // saved alignment score or change an existing route lock.
        for n in [offset + 4, offset + 16] {
            image[n] = limit + 1;
            let word = u32::from_le_bytes(image[n..n + 4].try_into()?);
            if !s
                .memory
                .write32_privileged(t.exheader.text.address + n as u32, word)
            {
                return Err("Cannot apply neutral limit".into());
            }
        }
        println!("neutral_limit={limit} alignment_query={pc:#x}");
        active.modified = true;
    }
    let code = image.as_slice();
    println!("active_code_sha256={:x}", Sha256::digest(code));
    let mut hooks = Vec::new();
    if o.aspect != projection::BASE {
        hooks.extend_from_slice(if revised {
            projection::UPDATE_HOOKS
        } else {
            projection::HOOKS
        });
    }
    if !o.console {
        hooks.extend_from_slice(if revised {
            crate::camera::UPDATE_HOOKS
        } else {
            crate::camera::HOOKS
        });
        hooks.extend_from_slice(if revised {
            crate::exits::UPDATE_HOOKS
        } else {
            crate::exits::HOOKS
        });
    }
    let rules = std::mem::take(&mut active.logic);
    if revised {
        crate::packages::logic::install_at(rules, &mut hooks, crate::packages::update_address);
    } else {
        crate::packages::logic::install(rules, &mut hooks);
    }
    active.modified |= changed;
    println!("patched={changed} modified={}", active.modified);
    let pcs = hooks.iter().map(|h| h.0).collect::<Vec<_>>();
    let start = Instant::now();
    let hints = include_str!("usa.entries")
        .lines()
        .map(|s| u32::from_str_radix(s, 16))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let image = zakuro_aot::compile_title(
        TITLE,
        &t.exheader,
        code,
        &pcs,
        &hints,
        Default::default(),
        |_, _| {},
    );
    let (lib, entries) =
        mido::bind_image(image, &hooks, projection::state(o.aspect), &mut s.memory)?;
    if o.trace {
        let text = &t.exheader.text;
        s.hints = Some(zakuro_core::hints::Hints::new(
            &o.data.join(if russian {
                "ru-1"
            } else if updated {
                "usa-update"
            } else {
                "usa"
            }),
            text.address..text.address + text.num_pages * 4096,
        ));
    }
    println!("backend=direct abi={} entries={entries} hints={} codegen_ms={} resolution={} aspect={:.4} interpolation={}",recomp_abi::ABI,hints.len(),start.elapsed().as_millis(),s.gpu.scale(),o.aspect,s.gpu.interpolates());
    s.recompiled = Some(lib);
    Ok(s)
}

// Retail locations from https://gbatemp.net/threads/684175/ . UDE already
// branches from all three retail sites into its own effect selectors. On
// the verified expanded image force just the requested selector (BNE -> B).
// This keeps the callbacks, flag restoration and other UDE options intact.
pub(crate) fn screen_edits(code: &str, effect: u8) -> &'static [(usize, u32)] {
    const fn focus(x: usize) -> [(usize, u32); 4] {
        [
            (x, 0xee301a40),
            (x + 4, 0xeeb00a61),
            (x + 12, 0xee702ae0),
            (x + 16, 0xeef00a42),
        ]
    }
    const fn clear(a: usize, b: usize) -> [(usize, u32); 4] {
        [
            (a, 0xe3a00000),
            (a + 4, 0xe12fff1e),
            (b, 0xe3a00000),
            (b + 4, 0xe12fff1e),
        ]
    }
    const BASE_FOCUS: [(usize, u32); 4] = focus(0xdd070);
    const UPDATE_FOCUS: [(usize, u32); 4] = focus(0xdd178);
    const BASE_CLEAR: [(usize, u32); 4] = clear(0x8300, 0x84f0);
    const UPDATE_CLEAR: [(usize, u32); 4] = clear(0x835c, 0x854c);
    match (code, effect) {
        (CODE, 1) => &BASE_FOCUS,
        (CODE, 2) => &BASE_CLEAR,
        (UPDATE_CODE, 1) => &UPDATE_FOCUS,
        (UPDATE_CODE, 2) => &UPDATE_CLEAR,
        (crate::community::EDITION, 1) => &[(0x3f9268, 0xea000004)],
        (crate::community::EDITION, 2) => &[(0x3f92b4, 0xea000003), (0x3f92ec, 0xea000003)],
        _ => &[],
    }
}

#[test]
fn edition_uses_its_own_effect_selectors_only() {
    let code = crate::community::EDITION;
    assert!(screen_edits(code, 0).is_empty());
    for mode in [1, 2] {
        let edits = screen_edits(code, mode);
        assert_eq!(edits.len(), mode as usize);
        assert!(edits.iter().all(|(at, _)| *at > 0x3f9000 && *at % 4 == 0));
        assert!(screen_edits("unknown", mode).is_empty());
        assert_eq!(screen_edits(CODE, mode).len(), 4);
        assert_eq!(screen_edits(UPDATE_CODE, mode).len(), 4);
    }
}
