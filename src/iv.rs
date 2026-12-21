use crate::{projection, Options, Result};
use sha2::{Digest, Sha256};
use std::{path::Path, sync::Arc, time::Instant};
use zakuro_core::{loader, recompiled::Library, Config, System};

pub(crate) const TITLE: u64 = 0x0004_0000_000E_5C00;
pub(crate) const CODE: &str = "1f98884fe997af22e032a14c51a46c872b05b0e079a0f29e307b0e059cfaa558";
const _: () = assert!(recomp_abi::ABI == 8);

pub fn verify(path: &Path) -> Result<Vec<u8>> {
    if !path.is_file() {
        return Err(format!("Game file not found: {}", path.display()).into());
    }
    let t = zakuro_fs::Title::load(path)?;
    if t.program_id() != TITLE || t.ncch.product_code != "CTR-P-AMXE" || t.romfs.is_none() {
        return Err(
            "Expected the decrypted USA cartridge of Shin Megami Tensei IV (CTR-P-AMXE)".into(),
        );
    }
    // A partial copy can contain the full executable and RomFS directory.
    // Trimmed cartridges can omit padding beyond the game partition.
    if t.ncch_offset() + t.ncch.romfs_offset + t.ncch.romfs_size > t.shared_image().len() as u64 {
        return Err("Incomplete game file. The RomFS extends beyond the end of the file.".into());
    }
    let code = t.code()?;
    let digest = format!("{:x}", Sha256::digest(&code));
    if digest != CODE {
        return Err(format!("Unsupported IV code revision {digest}").into());
    }
    println!(
        "program={TITLE:016X} product={} code_sha256={digest}",
        t.ncch.product_code
    );
    Ok(code.to_vec())
}

pub fn boot(
    o: &Options,
    clock: Option<u64>,
    code: &[u8],
    shared: Option<Arc<zakuro_gpu::SharedDevice>>,
) -> Result<System> {
    let device = if shared.is_some() {
        shared
    } else if o.interpolate {
        Some(Arc::new(zakuro_gpu::SharedDevice::new()?))
    } else {
        None
    };
    let mut s = loader::load(
        &o.game,
        Config {
            data_dir: Some(o.data.clone()),
            mod_data_dir: o.prefs.mods.voice_root(&o.data),
            clock,
            resolution: o.resolution,
            device,
            hardware_renderer: true,
            interpolate: o.interpolate,
            texture_packs: false,
            find_recompiled: false,
            ..Default::default()
        },
    )?;
    if !o.console {
        if !o.headless {
            s.gpu.prewarm_display_layers();
        }
        s.gpu.enable_anisotropy();
    }
    let t = s.title.as_ref().ok_or("Missing cartridge")?;
    let root = o.prefs.mods.voice_root(&o.data);
    if zakuro_core::mods::code(t, Some(root.as_deref().unwrap_or(&o.data)))?.1 {
        return Err("Code patches are unsupported for this revision".into());
    }
    let hooks = if o.aspect == projection::BASE {
        &[][..]
    } else {
        projection::HOOKS
    };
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
            .with_overrides(hooks)
            .with_plugin_state(projection::state(o.aspect)),
    );
    if lib.check(&mut s.memory) != 0 {
        return Err("AOT code mismatch".into());
    }
    if o.trace {
        let text = &t.exheader.text;
        s.hints = Some(zakuro_core::hints::Hints::new(
            &o.data.join("usa"),
            text.address..text.address + text.num_pages * 4096,
        ));
    }
    println!("backend=direct abi={} entries={entries} hints={} codegen_ms={} resolution={} aspect={:.4} interpolation={}",recomp_abi::ABI,hints.len(),start.elapsed().as_millis(),s.gpu.scale(),o.aspect,s.gpu.interpolates());
    s.recompiled = Some(lib);
    Ok(s)
}
