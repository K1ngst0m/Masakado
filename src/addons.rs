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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Update,
    Dlc,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Self::Update => "update.toml",
            Self::Dlc => "dlc.toml",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Update => "USA IV update",
            Self::Dlc => "USA IV DLC",
        }
    }
    fn validate(self, path: &Path) -> Result<(u16, usize)> {
        match self {
            Self::Update => update(path),
            Self::Dlc => dlc(path),
        }
    }
    pub fn change(
        self,
        window: &sdl3::video::Window,
        events: &mut sdl3::EventPump,
        data: &Path,
    ) -> Result<bool> {
        use crate::content;
        let current = content::read(data, self.key()).unwrap_or_default();
        let op = action(window, self.name(), current.as_deref())?;
        if matches!(op, Action::Cancel) {
            return Ok(false);
        }
        Ok(content::change(
            data,
            self.key(),
            matches!(op, Action::Forget),
            || mido::profile::pick_file(Some(window), "All files", events, self.name(), "cia"),
            |p| self.validate(p),
        )?
        .is_some())
    }
}
impl Addons {
    pub fn resolve(
        &mut self,
        data: &Path,
        local: bool,
        no_update: bool,
        no_dlc: bool,
    ) -> Result<()> {
        for (slot, kind, disabled) in [
            (&mut self.update, Kind::Update, no_update),
            (&mut self.dlc, Kind::Dlc, no_dlc),
        ] {
            if slot.is_some() && disabled {
                return Err(format!("Conflicting options for {}", kind.name()).into());
            }
            match crate::content::fallback(
                data,
                kind.key(),
                local && !disabled,
                slot.is_some(),
                |p| {
                    kind.validate(p)?;
                    Ok(p.to_owned())
                },
            ) {
                Ok(Some(p)) => *slot = Some(p),
                Ok(None) => (),
                Err(e) => {
                    let msg=format!("{} unavailable: {e}\nStarting without it. Replace or remove it in Mods before loading a dependent save.",kind.name());
                    sdl3::messagebox::show_simple_message_box(
                        sdl3::messagebox::MessageBoxFlag::WARNING,
                        "Masakado",
                        &msg,
                        None,
                    )
                    .map_err(|_| msg)?;
                }
            }
        }
        Ok(())
    }

    pub fn set(&mut self, key: &str, path: PathBuf) -> Result<()> {
        if crate::content::omitted(&path) {
            return Ok(());
        }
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

    pub fn check(&self, setup: bool) -> Result<serde_json::Value> {
        let mut receipt = serde_json::json!({});
        for (key, path, kind) in [
            ("update", &self.update, Kind::Update),
            ("dlc", &self.dlc, Kind::Dlc),
        ] {
            if let Some(path) = path {
                mido::support::stage(match kind {
                    Kind::Update => "validate update",
                    Kind::Dlc => "validate DLC",
                });
                match kind.validate(path) {
                    Ok((version, count)) => {
                        mido::support::content(key, version.into(), count);
                        receipt[key] = serde_json::json!({"version":version,"contents":count});
                    }
                    Err(e) => {
                        let reason = e.to_string().replace(['\r', '\n'], " ");
                        if setup {
                            mido::profile::wrong_input(key, &reason);
                        }
                        return Err(format!("{key}: {reason}").into());
                    }
                }
            }
        }
        Ok(receipt)
    }
}

fn update(path: &Path) -> Result<(u16, usize)> {
    mido::mods::check_addon_slot(path, UPDATE)?;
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
    Ok((package.version, 1))
}

fn dlc(path: &Path) -> Result<(u16, usize)> {
    mido::mods::check_addon_slot(path, DLC)?;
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
    Ok((package.version, count as usize))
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
        assert_eq!(addons.check(false).unwrap()["dlc"]["contents"], 1);
        crate::content::remember(dir.path(), "dlc.toml", Some(&path)).unwrap();
        for (local, off, expected) in [
            (true, false, true),
            (false, false, false),
            (true, true, false),
        ] {
            let mut next = Addons::default();
            next.resolve(dir.path(), local, false, off).unwrap();
            assert_eq!(next.dlc.is_some(), expected);
        }
        assert!(addons.resolve(dir.path(), true, false, true).is_err());
        assert!(addons.set("--dlc", path.clone()).is_err());
        assert!(update(&path)
            .unwrap_err()
            .to_string()
            .contains("Selected DLC"));
        let wrong = dir.path().join("wrong.cia");
        std::fs::write(&wrong, cia(UPDATE, 1, &[(0, Some(&data))])).unwrap();
        assert!(dlc(&wrong)
            .unwrap_err()
            .to_string()
            .contains("Selected an update"));
        std::fs::write(&wrong, cia(0x0004_008c_0019_a200, 1, &[(0, Some(&data))])).unwrap();
        assert!(dlc(&wrong)
            .unwrap_err()
            .to_string()
            .contains("different title"));
        let foreign = ncch(UPDATE, Some(&[0; 16]), &[]);
        std::fs::write(&path, cia(UPDATE, 1, &[(0, Some(&foreign))])).unwrap();
        assert!(update(&path).unwrap_err().to_string().contains("revision"));
    }
}

/// Confirm before forgetting an existing local selection. The running
/// guest keeps its open archive until a new session starts.
pub enum Action {
    Cancel,
    Choose,
    Forget,
}
pub fn action(
    window: &sdl3::video::Window,
    name: &str,
    current: Option<&Path>,
) -> mido::Result<Action> {
    use sdl3::messagebox::*;
    let Some(path) = current else {
        return Ok(Action::Choose);
    };
    let buttons = [
        ButtonData {
            flags: MessageBoxButtonFlag::ESCAPEKEY_DEFAULT,
            button_id: 0,
            text: "Cancel",
        },
        ButtonData {
            flags: MessageBoxButtonFlag::RETURNKEY_DEFAULT,
            button_id: 1,
            text: "Replace",
        },
        ButtonData {
            flags: MessageBoxButtonFlag::empty(),
            button_id: 2,
            text: "Remove",
        },
    ];
    Ok(match show_message_box(MessageBoxFlag::INFORMATION,&buttons,name,&format!("{}\nChanges apply on the next launch. Removing this selection keeps the original file.",path.display()),Some(window),None)?{
        ClickedButton::CustomButton(b) if b.button_id==1=>Action::Choose,
        ClickedButton::CustomButton(b) if b.button_id==2=>Action::Forget,
        _=>Action::Cancel
    })
}
