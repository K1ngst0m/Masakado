use crate::{projection, Options, Result};
use sha2::{Digest, Sha256};
use std::{path::Path, sync::Arc, time::Instant};
use zakuro_core::{loader, recompiled::Library, Config, System};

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
    let mut s = loader::load(
        &o.game,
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
    let (image, changed) = zakuro_core::mods::code(t, Some(root.as_deref().unwrap_or(&o.data)))?;
    let code = image.as_slice();
    if changed && code.len() != t.code()?.len() {
        return Err("IV code patches must preserve the original image size".into());
    }
    let digest = format!("{:x}", Sha256::digest(code));
    let russian = digest == crate::packages::RUSSIAN.code;
    if updated && !russian && digest != UPDATE_CODE {
        return Err("This code mod is not verified for the USA update. Disable the code mod or remove the update.".into());
    }
    let revised = digest == UPDATE_CODE || russian;
    println!("active_code_sha256={digest}");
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
    }
    let rules = std::mem::take(&mut active.logic);
    if revised {
        crate::packages::logic::install_at(rules, &mut hooks, crate::packages::update_address);
    } else {
        crate::packages::logic::install(rules, &mut hooks);
    }
    println!("patched={changed} modified={}", active.modified || changed);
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
    let entries = image.entries.len();
    if entries == 0 || !image.entries.windows(2).all(|p| p[0].0 < p[1].0) {
        return Err("Invalid AOT image".into());
    }
    let mut lib = Library::direct(
        image
            .into_loaded_exec()?
            .with_overrides(&hooks)
            .with_plugin_state(projection::state(o.aspect)),
    );
    if lib.check(&mut s.memory) != 0 {
        return Err("AOT code mismatch".into());
    }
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
