//! Supported add-ons are installed per profile. Archives are identified by
//! contents, not by the user's filename. No code, saves or settings are imported.
use crate::{settings::Settings, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Seek},
    path::{Path, PathBuf},
    sync::Arc,
};
use zakuro_gpu::pack::{Pack, Rules};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Buttons {
    #[default]
    Default,
    Normal,
    Flipped,
}
impl Buttons {
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Normal => "normal",
            Self::Flipped => "flipped",
        }
    }
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "default" => Ok(Self::Default),
            "normal" => Ok(Self::Normal),
            "flipped" => Ok(Self::Flipped),
            _ => Err("Expected default, normal or flipped".into()),
        }
    }
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub japanese: bool,
    pub hd: bool,
    pub buttons: Buttons,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Addon {
    Japanese,
    Hd,
    Normal,
    Flipped,
}
use Addon::*;
impl Addon {
    fn digest(self) -> &'static str {
        match self {
            Japanese => "41961f09049bb9d03c508b1668b2a7bcdf344aaaa91bbdb8aa22402c0be218e9",
            Hd => "e5ad874d6ab9da8655702b4a9ef819fa47c838405a4ec555df3d932612c2f4cd",
            Normal => "e86b11594fde41d66541567ca3e37d17268b7dccd06a9daf6512d16ed3682610",
            Flipped => "73ffecff06360808701d4ae25bce5943c6de7383f4df5ec989c7ca5de8176968",
        }
    }
    fn dir(self) -> &'static str {
        // Pack walks directories in lexical order. Give the selected button
        // overlay first claim on any duplicate hash, including mip variants.
        match self {
            Japanese => "japanese",
            Hd => "textures/hd",
            Normal => "textures/buttons-normal",
            Flipped => "textures/buttons-flipped",
        }
    }
    fn path(self, data: &Path) -> PathBuf {
        data.join("add-ons").join(self.dir())
    }
    pub fn installed(self, data: &Path) -> bool {
        fs::read_to_string(self.path(data).join("installed.sha256"))
            .is_ok_and(|s| s == self.digest())
    }
    pub fn enable(self, p: &mut Selection) {
        match self {
            Japanese => p.japanese = true,
            Hd => p.hd = true,
            Normal => p.buttons = Buttons::Normal,
            Flipped => p.buttons = Buttons::Flipped,
        }
    }
}
fn extract_voice(file: File, stage: &Path) -> Result<()> {
    let size = file.metadata()?.len();
    let mut archive = sevenz_rust::SevenZReader::new(file, size, sevenz_rust::Password::empty())?;
    let mut count = 0;
    archive.for_each_entries(|e, r| {
        if e.is_directory() {
            return Ok(true);
        }
        let name = e
            .name()
            .strip_prefix("Undub/00040000000E5C00/romfs/")
            .ok_or_else(|| sevenz_rust::Error::other("Wrong title"))?;
        if !matches!(
            name.rsplit_once('/'),
            Some(("snd/voice" | "snd/stream" | "moflex", _)) | Some(("snd", "sdds4.bcsar"))
        ) || name.contains(['\\', ':'])
            || name.split('/').any(|s| matches!(s, "" | "." | ".."))
        {
            return Err(sevenz_rust::Error::other("Unexpected audio path"));
        }
        let path = stage.join("mods/00040000000E5C00/romfs").join(name);
        fs::create_dir_all(path.parent().unwrap())?;
        if io::copy(r, &mut File::create_new(path)?)? != e.size() {
            return Err(sevenz_rust::Error::other("Short audio file"));
        }
        count += 1;
        Ok(true)
    })?;
    if count != 7934 {
        return Err(format!("Incomplete voice pack ({count} files)").into());
    }
    Ok(())
}
fn extract_png(file: File, stage: &Path, hd: bool) -> Result<()> {
    let mut zip = zip::ZipArchive::new(file)?;
    let mut count = 0;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        if f.is_dir() || f.name()? == "Characters/Mask.png" {
            continue;
        }
        let path = f.enclosed_name().ok_or("Invalid texture path")?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Invalid texture name")?;
        if !name.starts_with("tex1_") || !name.ends_with(".png") || f.is_symlink() {
            return Err("Expected Citra PNG textures".into());
        }
        let target = stage.join(path);
        fs::create_dir_all(target.parent().unwrap())?;
        let size = f.size();
        if io::copy(&mut f, &mut File::create_new(target)?)? != size {
            return Err("Incomplete texture".into());
        }
        count += 1;
    }
    if count != if hd { 1583 } else { 19 } {
        return Err("Incomplete texture pack".into());
    }
    Ok(())
}

pub fn install(data: &Path, source: &Path) -> Result<Addon> {
    let mut file = File::open(source)?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    let hash = format!("{:x}", hash.finalize());
    let addon = [Japanese, Hd, Normal, Flipped]
        .into_iter()
        .find(|p| p.digest() == hash)
        .ok_or("Unsupported or incomplete mod archive")?;
    if addon.installed(data) {
        return Ok(addon);
    }
    file.rewind()?;
    let dest = addon.path(data);
    let root = data.join("add-ons");
    fs::create_dir_all(dest.parent().unwrap())?;
    let stage = tempfile::tempdir_in(root)?;
    if addon == Japanese {
        extract_voice(file, stage.path())?
    } else {
        extract_png(file, stage.path(), addon == Hd)?
    }
    fs::write(stage.path().join("installed.sha256"), hash)?;
    fs::rename(stage.path(), dest)?;
    Ok(addon)
}
pub fn import(data: &Path, files: &[PathBuf]) -> Result<()> {
    let _lock = crate::saves::Session::acquire(data)?;
    let old = Settings::load(data)?;
    let mut prefs = old;
    for file in files {
        let addon = install(data, file)?;
        addon.enable(&mut prefs.mods);
        println!("installed={addon:?}");
    }
    prefs.save_changes(old, data)
}

impl Selection {
    pub fn voice_root(self, data: &Path) -> Option<PathBuf> {
        self.japanese.then(|| Japanese.path(data))
    }
    // Removing an optional package outside the game must never lock the
    // player out of the settings page. Explicit CLI requests remain strict.
    pub fn available(self, data: &Path) -> Self {
        Self {
            japanese: self.japanese && Japanese.installed(data),
            hd: self.hd && Hd.installed(data),
            buttons: match self.buttons {
                Buttons::Normal if Normal.installed(data) => Buttons::Normal,
                Buttons::Flipped if Flipped.installed(data) => Buttons::Flipped,
                _ => Buttons::Default,
            },
        }
    }
    pub fn check(self, data: &Path) -> Result<()> {
        for (enabled, addon) in [
            (self.japanese, Japanese),
            (self.hd, Hd),
            (self.buttons == Buttons::Normal, Normal),
            (self.buttons == Buttons::Flipped, Flipped),
        ] {
            if enabled && !addon.installed(data) {
                return Err(format!(
                    "{addon:?} is missing. Install its archive with --install-mod."
                )
                .into());
            }
        }
        Ok(())
    }
    pub fn pack(self, data: &Path) -> Result<Option<Arc<Pack>>> {
        println!(
            "voice={} hd={} buttons={}",
            if self.japanese { "ja" } else { "en" },
            self.hd,
            self.buttons.name()
        );
        if !self.hd && self.buttons == Buttons::Default {
            return Ok(None);
        }
        let rules = Rules {
            prewarm: true,
            ..Default::default()
        };
        let pack = Pack::open_filtered(&data.join("add-ons/textures"), &rules, |path| {
            (self.hd && path.starts_with("hd"))
                || (self.buttons == Buttons::Normal && path.starts_with("buttons-normal"))
                || (self.buttons == Buttons::Flipped && path.starts_with("buttons-flipped"))
        })
        .ok_or("No usable textures in selected packs")?;
        Ok(Some(Arc::new(pack)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Command, Menu, Row};
    #[test]
    fn wrong_archive_never_overwrites_preferences_or_saves() -> Result<()> {
        let t = tempfile::tempdir()?;
        let d = t.path();
        fs::create_dir(d.join("user"))?;
        fs::write(d.join("user/save"), b"untouched")?;
        fs::write(d.join("settings.toml"), "volume=45\n")?;
        let archive = d.join("undub.7z");
        fs::write(&archive, b"wrong game")?;
        assert!(import(d, &[archive]).is_err());
        assert_eq!(fs::read(d.join("user/save"))?, b"untouched");
        assert_eq!(fs::read_to_string(d.join("settings.toml"))?, "volume=45\n");
        assert!(!d.join("add-ons").exists());
        Ok(())
    }

    #[test]
    fn menu_skips_absent_packs_and_restores_original_controls() -> Result<()> {
        let t = tempfile::tempdir()?;
        let d = t.path();
        let initial = Settings::default();
        let mut menu = Menu::new(initial, true);
        menu.apply(Command::Previous);
        menu.apply(Command::Previous);
        menu.apply(Command::Confirm);
        assert_eq!(menu.rows()[menu.index], Row::Return);
        menu.apply(Command::Next);
        menu.apply(Command::Confirm);
        assert!(!menu.prefs.mods.japanese && menu.notice.is_some());
        for m in [Japanese, Hd, Flipped] {
            fs::create_dir_all(m.path(d))?;
            fs::write(m.path(d).join("installed.sha256"), m.digest())?;
        }
        menu.scan_mods(d);
        for cmd in [
            Command::Confirm,
            Command::Next,
            Command::Confirm,
            Command::Next,
            Command::Right,
        ] {
            menu.apply(cmd);
        }
        assert_eq!(
            menu.prefs.mods,
            Selection {
                japanese: true,
                hd: true,
                buttons: Buttons::Flipped
            }
        );
        menu.prefs.save_changes(initial, d)?;
        let saved = Settings::load(d)?;
        assert_eq!(saved, menu.prefs);
        assert!(saved.mods.check(d).is_ok());
        menu.apply(Command::Left);
        assert_eq!(menu.prefs.mods.buttons, Buttons::Default);
        menu.apply(Command::Back);
        assert_eq!(menu.rows()[menu.index], Row::Mods);
        fs::remove_file(Japanese.path(d).join("installed.sha256"))?;
        assert!(saved.mods.check(d).is_err());
        assert_eq!(
            saved.mods.available(d),
            Selection {
                japanese: false,
                ..saved.mods
            }
        );
        Ok(())
    }

    #[test]
    fn overlay_precedes_hd_and_only_one_button_set_is_visible() -> Result<()> {
        use zakuro_gpu::texture::TextureFormat;
        let t = tempfile::tempdir()?;
        let d = t.path();
        let bytes = [0u8; 8 * 8 * 4];
        let hash = zakuro_gpu::pack::texture_id(&bytes);
        for (m, r) in [(Hd, 1), (Normal, 2), (Flipped, 3)] {
            fs::create_dir_all(m.path(d))?;
            let mut pix = tiny_skia::Pixmap::new(8, 8).unwrap();
            pix.fill(tiny_skia::Color::from_rgba8(r, 0, 0, 255));
            pix.save_png(m.path(d).join(format!("tex1_8x8_{hash:016X}_0.png")))?;
        }
        for (hd, buttons, expected) in [
            (true, Buttons::Normal, 2),
            (true, Buttons::Flipped, 3),
            (true, Buttons::Default, 1),
            (false, Buttons::Normal, 2),
        ] {
            let p = Selection {
                hd,
                buttons,
                ..Default::default()
            }
            .pack(d)?
            .unwrap();
            let material = p
                .find(&bytes, TextureFormat::Rgba8, 8, 8, &mut vec![])
                .unwrap();
            let picture = material.picture(1024).unwrap();
            assert_eq!(picture.texels[0], expected);
            assert_eq!(p.counts(), (1, 1));
        }
        assert!(Selection::default().pack(d)?.is_none());
        Ok(())
    }
}
