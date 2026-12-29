//! Convert known releases into ordinary managed packages. Only process
//! files from the player's archive. Do not extract launchers or scripts.
use crate::{iv, Result};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Seek, Write},
    path::Path,
};

pub const EDITION: &str = "c1ccef86e41bd299b7946fb4d7feeb1ec257071a8b47e98110cbeff9003409e3";
#[derive(Clone, Copy)]
enum Mod {
    Samurai,
    Choices,
    Edition(bool),
}
fn identify(file: &mut File, progress: &dyn Fn(u8) -> bool) -> Result<Option<Mod>> {
    let len = file.metadata()?.len();
    if !matches!(len, 220397 | 144481 | 42917 | 45473 | 43982) {
        return Ok(None);
    }
    let digest = mido::mods::browser::read_archive(file, len, std::io::sink(), progress)?;
    file.rewind()?;
    Ok(match digest.as_str(){
    "494931660ea289dac7595cbe57ff06129fda5158e6a6f52dcf8464572b9480bd"=>Some(Mod::Samurai),
    "b162f26e2dc584c9ee8a349ad68bdc0d989fccaa8ec69e6c91b7c449892e3c74"=>Some(Mod::Choices),
    "3681c83a3e990119a0a3e2317ed9a107e86cd608bba5a5af9993076c7b130cb6"=>Some(Mod::Edition(true)),
    "951967334417eb1bd729bc67a9171a5113b9c9bab73ff2e06fc6aaae177aee6a"=>Some(Mod::Edition(false)),
    "906a9fd4fc551ee483cacfd8b9bb7e68bf217453b65c685f71033c3f4ab4a4e4"=>return Err("Use the USA 1.0 Base Emulator package with the base game. The Luma update requires options.dat.".into()),
    _=>None
    })
}
pub fn recognized(path: &Path) -> Result<bool> {
    Ok(identify(&mut File::open(path)?, &|_| true)?.is_some())
}
pub fn normalize_archive(file: &mut File, progress: &dyn Fn(u8) -> bool) -> Result<Option<File>> {
    let Some(kind) = identify(file, progress)? else {
        return Ok(None);
    };
    let mut assets = BTreeMap::new();
    let id = match kind {
        Mod::Samurai => {
            let len = file.metadata()?.len();
            let mut archive =
                sevenz_rust::SevenZReader::new(file, len, sevenz_rust::Password::empty())?;
            archive.for_each_entries(|entry, r| {
                if entry.is_directory() {
                    return Ok(true);
                }
                let path = entry
                    .name()
                    .strip_prefix("00040000000E5C00/romfs/")
                    .filter(|p| p.starts_with("player/") && p.ends_with(".bam"))
                    .ok_or_else(|| sevenz_rust::Error::other("Unexpected armor entry"))?;
                let mut bytes = Vec::new();
                r.read_to_end(&mut bytes)?;
                assets.insert(path.to_owned(), bytes);
                Ok(true)
            })?;
            "default-samurai"
        }
        Mod::Choices => {
            let mut z = zip::ZipArchive::new(file)?;
            for i in 0..z.len() {
                let mut entry = z.by_index(i)?;
                if entry.is_dir() {
                    continue;
                }
                let path = entry.name()?.to_string();
                if let Some((_, target)) = path
                    .split_once("/romfs/")
                    .filter(|(_, s)| s.ends_with(".mbm"))
                {
                    let mut bytes = vec![];
                    entry.read_to_end(&mut bytes)?;
                    assets.insert(target.to_owned(), bytes);
                }
            }
            "dialogue-cheat-sheet"
        }
        Mod::Edition(bps) => {
            let mut z = zip::ZipArchive::new(file)?;
            let mut bytes = vec![];
            let path = if bps {
                "00040000000E5C00/code.bps"
            } else {
                "luma/titles/00040000000E5C00/code.ips"
            };
            z.by_name(path)?.read_to_end(&mut bytes)?;
            assets.insert("edition.patch".to_owned(), bytes);
            "unofficial-definitive-edition"
        }
    };
    if assets.is_empty() {
        return Err("No compatible assets".into());
    }
    let mut manifest = format!(
        "api = 1\nid = {id:?}\nversion = \"1\"\ncode_sha256 = {:?}\n",
        iv::CODE
    );
    if matches!(kind, Mod::Edition(_)) {
        manifest += "code_patch = \"edition.patch\"\n";
    } else {
        manifest += "[files]\n";
        for name in assets.keys() {
            manifest += &format!("{name:?} = {name:?}\n");
        }
    }
    assets.insert("mod.toml".to_owned(), manifest.into_bytes());
    let mut zip = zip::ZipWriter::new(tempfile::tempfile()?);
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .last_modified_time(zip::DateTime::default());
    for (name, bytes) in assets {
        mido::mods::safe_path(&name)?;
        zip.start_file(name, opt)?;
        zip.write_all(&bytes)?;
    }
    let mut output = zip.finish()?;
    output.rewind()?;
    Ok(Some(output))
}
// This pair of patches has the same verified output and revised data
// layout. No other package gets to change segment boundaries.
pub fn extended_patch(patch: &[u8], base: &[u8]) -> Result<Option<Vec<u8>>> {
    let code = match format!("{:x}", Sha256::digest(patch)).as_str() {
        "3b328d976798982f7d448f3dcb4840325a9e64848654d96d54a64b2ead55d6f9" => {
            zakuro_fs::patch::bps(patch, base)?
        }
        "d0b7a9056665145c7b0eef656dd9c38327aadc4db427083477fb3565b7da2948" => {
            zakuro_fs::patch::ips(patch, base)?
        }
        _ => return Ok(None),
    };
    if format!("{:x}", Sha256::digest(&code)) != EDITION {
        return Err("Unexpected Definitive Edition image".into());
    }
    Ok(Some(code))
}

pub fn configure_title(
    title: &mut zakuro_fs::Title,
    root: Option<&Path>,
    updated: bool,
) -> Result<bool> {
    let Some(root) = root else { return Ok(false) };
    let path = zakuro_core::mods::dir(root, iv::TITLE).join("code.bin");
    if !path.try_exists()? || path.metadata()?.len() != 0x407000 {
        return Ok(false);
    }
    if format!("{:x}", Sha256::digest(std::fs::read(path)?)) != EDITION {
        return Ok(false);
    }
    if updated {
        return Err("Disable the IV update before using Definitive Edition USA 1.0.".into());
    }
    let ex = &mut title.exheader;
    if ex.data.address != 0x42b000 || ex.text.num_pages != 0x2ff || ex.rodata.num_pages != 0x2c {
        return Err("Incompatible IV memory layout".into());
    }
    ex.data.num_pages = 0xdc;
    ex.data.size = 0xdc000;
    ex.bss_size = 0;
    Ok(true)
}
