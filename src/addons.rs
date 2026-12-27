//! IV uses Mido's native update and DLC mounts. Its AOT hooks and UI
//! readers are specific to the USA executable, unlike the files in RomFS.
use crate::{game::ptr, iv, pages::half, Result};
use std::path::{Path, PathBuf};
use zakuro_core::memory::Memory;

const UPDATE: u64 = iv::TITLE | 0x0000_000e_0000_0000;
const DLC: u64 = iv::TITLE | 0x0000_008c_0000_0000;

#[derive(Default, Clone)]
pub struct Addons {
    pub update: Option<PathBuf>,
    pub dlc: Option<PathBuf>,
}

impl Addons {
    pub fn set(&mut self, key: &str, path: PathBuf) -> Result<()> {
        let slot = match key {
            "--update" => &mut self.update,
            "--dlc" => &mut self.dlc,
            _ => return Err("Unknown add-on type".into()),
        };
        if slot.is_some() || path.as_os_str().is_empty() {
            return Err(format!("Choose one decrypted USA CIA for {key}").into());
        }
        *slot = Some(path);
        Ok(())
    }

    pub fn check(&self, setup: bool) -> Result<()> {
        for (key, path, check) in [
            ("update", &self.update, update as fn(&Path) -> Result<()>),
            ("dlc", &self.dlc, dlc),
        ] {
            if let Some(path) = path {
                if let Err(e) = check(path) {
                    let reason = e.to_string().replace(['\r', '\n'], " ");
                    if setup {
                        mido::profile::wrong_input(key, &reason);
                    }
                    return Err(format!("{key}: {reason}").into());
                }
            }
        }
        Ok(())
    }
}

fn update(path: &Path) -> Result<()> {
    let package = zakuro_fs::Update::load(path)?;
    if package.title_id != UPDATE || !matches!(package.title.program_id(), UPDATE | iv::TITLE) {
        return Err("Choose a USA Shin Megami Tensei IV update.".into());
    }
    let digest = iv::check_code(&package.title.code()?, true)?;
    let title = &package.title;
    if title.ncch.has_romfs()
        && (title.romfs.is_none()
            || title.ncch_offset() + title.ncch.romfs_offset + title.ncch.romfs_size
                > title.shared_image().len() as u64)
    {
        return Err("The update RomFS is incomplete.".into());
    }
    println!(
        "update={} update_code_sha256={digest}",
        zakuro_fs::version_name(package.version)
    );
    Ok(())
}

fn dlc(path: &Path) -> Result<()> {
    let package = zakuro_fs::Dlc::load(path)?;
    let count = mido::mods::check_dlc(
        &package,
        DLC,
        [
            "Choose USA Shin Megami Tensei IV DLC.",
            "Choose decrypted USA IV DLC.",
            "Choose intact USA IV DLC.",
        ],
        |_, _, _| Ok(()),
    )?;
    if count == 0 {
        return Err("The DLC contains no installed content.".into());
    }
    println!(
        "dlc={} contents={count}",
        zakuro_fs::version_name(package.version)
    );
    Ok(())
}

// The guest merges the installed contents into dynamic tables. Order depends
// on the installed set and differs from the quest journal's sort order.
fn record(m: &Memory, descriptor: u32, stride: u32, key: u32, id: u16) -> Option<u32> {
    let table = ptr(m, 0x433158)? + descriptor;
    let count = m.plain_read32(table)?;
    if !(1..=256).contains(&count) {
        return None;
    }
    let first = ptr(m, table + 4)?;
    (0..count)
        .map(|i| first + i * stride)
        .find(|&at| half(m, at + key) == Some(id))
}

pub fn quest(m: &Memory, id: u16) -> Option<u32> {
    record(m, 0x384, 436, 0, id)
}

pub fn item(m: &Memory, id: u16) -> Option<u32> {
    match id {
        61..=830 => record(m, 0x3b4, 168, 80, id),
        831..=950 => record(m, 0x39c, 88, 80, id),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zakuro_fs::testing::{cia, ncch};
    #[test]
    fn reject_invalid_containers_before_opening_saves() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("DLC copy.cia");
        let data = ncch(DLC, None, &[("test.bin", b"test")]);
        let valid = cia(DLC, 1, &[(1, Some(&data))]);
        for bytes in [
            cia(0x0004_008c_0019_a200, 1, &[(1, Some(&data))]),
            cia(DLC, 1, &[(1, None)]),
            cia(DLC, 1, &[(1, Some(&data)), (1, Some(&data))]),
            valid[..valid.len() - 1].to_vec(),
        ] {
            std::fs::write(&path, bytes).unwrap();
            assert!(dlc(&path).is_err());
        }
        std::fs::write(&path, valid).unwrap();
        let mut addons = Addons::default();
        addons.set("--dlc", path.clone()).unwrap();
        addons.check(false).unwrap();
        assert!(addons.set("--dlc", path.clone()).is_err());
        assert!(update(&path).is_err());
        let foreign = ncch(UPDATE, Some(&[0; 16]), &[]);
        std::fs::write(&path, cia(UPDATE, 1, &[(0, Some(&foreign))])).unwrap();
        assert!(update(&path).unwrap_err().to_string().contains("revision"));
    }
}
