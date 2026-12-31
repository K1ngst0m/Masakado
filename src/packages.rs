//! The IV resource and call-site bindings for the Mido package loader.
use crate::iv::{CODE as CODE_SHA, TITLE};
const TITLE_NAME: &str = "Masakado USA";
const ARCHIVE: bool = false;
pub(crate) const RUSSIAN: install::Translation = install::Translation {
    id: "smt-iv-ru",
    mirror: None,
    movie_tree: None,
    version: "1.0",
    locale: "ru",
    archive: "ce919d8169dc85dba88230b89b1f2cdb902df8c1a3b4971c0aa126e2454b08aa",
    code: "952ad9c9405db1a35894edd55594ee58fc25fbc97cd179434e5f074ac91f01d6",
    resources: "b1220791a3d9ff4b42f69c137bb0488070c2629cc574c73e250c8e9651eb1f1d",
};
pub(crate) use install::translation_layout;
const TRANSLATIONS: &[install::Translation] = &[RUSSIAN];

// The USA update and Russian v1.0 share the revised function layout. The
// settlement, enemy and skill records have the same field offsets.
pub(crate) fn update_address(pc: u32) -> u32 {
    match pc {
        hooks::REWARD_PC => 0x29e620,
        hooks::BATTLE_RETURN => 0x18c310,
        hooks::XP_PC => 0x3be7d0,
        hooks::COST_PC => 0x29a924,
        hooks::HERO_COST_PC => 0x29a9d4,
        _ => pc,
    }
}
use crate::community::{extended_patch, normalize_archive};
const EXTRA_EXTENSIONS: &[&str] = &["7z"];
use crate::mods::{inspect_extra, VerifiedAddon as Extra};
const FONTS: &[&str] = &[
    "gmaru_9_9",
    "rodin_12_12",
    "rodin_14_14",
    "rodin_16_16",
    "rodin_6_6",
];
fn use_installed(_: &Options) -> bool {
    true
}
fn font_only_locale() -> bool {
    false
}
fn automatic_recovery(o: &Options) -> bool {
    o.frames == u64::MAX
}
fn built_in_locale(text: &str) -> bool {
    text == "en"
}
fn voice(p: &crate::settings::Settings) -> &str {
    if p.mods.japanese {
        "ja"
    } else {
        "en"
    }
}
fn localized(p: &crate::settings::Settings) -> bool {
    p.mods.japanese || p.movie_policy == "ja"
}
fn mount_language(
    o: &Options,
    _live: bool,
    _title: &Title,
    _owners: &mut BTreeMap<String, String>,
    digest: &mut Sha256,
    _content: &mut BTreeMap<String, Vec<u8>>,
    _names: &mut Option<(Vec<u8>, Vec<u8>)>,
) -> Result<Option<std::sync::Arc<zakuro_fs::layered::Donor>>> {
    // The IV Undub is an installed RomFS tree, not a second game image.
    o.prefs.mods.check(&o.data)?;
    for path in o.prefs.mods.layers(&o.data, o.prefs.movie_policy) {
        if !path.is_dir() {
            return Err(format!("Missing Undub folder {}", path.display()).into());
        }
        digest.update(path.file_name().unwrap().as_encoded_bytes());
    }
    digest.update(crate::mods::Addon::Japanese.digest());
    Ok(None)
}
mod hooks {
    pub const SETTLEMENT_COUNTER: Option<usize> = None;
    pub const RESULT_TOTAL: Option<u32> = Some(0x3650);
    pub const REWARD_PC: u32 = 0x29e8c0;
    pub const BATTLE_RETURN: u32 = 0x18c210;
    pub const XP_PC: u32 = 0x3be9f8;
    pub const COST_PC: u32 = 0x29abc0;
    pub const HERO_COST_PC: u32 = 0x29ac70;
    pub const COST_REGISTER: usize = 0;
    pub const BATTLE: u32 = 0x435d90;
    pub const XP_OFFSET: u32 = 0x174 + 0x34;
}
pub mod textures {
    const PREWARM_BY_DEFAULT: bool = true;
    use super::TITLE;
    use crate::{i18n as text, Result};
    include!("../engine/adapters/textures/library.rs");
}
include!("../engine/adapters/framework.rs");

fn example_manifest(name: &str) -> Result<&'static str> {
    Ok(match name {
        "payout" => include_str!("../examples/mods/payout/mod.toml"),
        "training" => include_str!("../examples/mods/training/mod.toml"),

        _ => return Err("Unknown built-in mod".into()),
    })
}

#[test]
fn russian_build_needs_an_exact_match_even_if_the_name_and_layout_match() -> Result<()> {
    use std::io::Write;
    let manifest: Manifest = toml::from_str(&RUSSIAN.manifest())?;
    install::check_manifest(&manifest)?;
    assert_eq!(manifest.language.unwrap().locale, "ru");
    assert_eq!(manifest.code_patch.as_deref(), Some("code.bin"));

    let tmp = tempfile::tempdir()?;
    let data = tmp.path();
    install(data, None, &["training".into()])?;
    let catalog = data.join("mods/installed.toml");
    let original = fs::read(&catalog)?;
    let path = data.join("SMT_IV_RU_v1.0.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&path)?);
    zip.start_file(
        format!("{TITLE:016X}/code.bin"),
        zip::write::SimpleFileOptions::default(),
    )?;
    zip.write_all(b"unknown build")?;
    drop(zip.finish()?);
    let error = crate::mods::import(data, &[path]).unwrap_err();
    assert!(error.to_string().contains("Unsupported translation build"));
    assert_eq!(fs::read(catalog)?, original);
    Ok(())
}

fn check_code_options(options: &Options, digest: &str) -> Result<()> {
    if options.prefs.visual_fix != 0
        && crate::iv::screen_edits(digest, options.prefs.visual_fix).is_empty()
    {
        return Err("Set Screen effects to Original before using this code mod.".into());
    }
    Ok(())
}
