//! Supported add-ons are installed per profile. Archives are identified by
//! contents. API 1 manifests and texture libraries use the shared installers.
use crate::{settings::Settings, Options, Result};
use ::mido::mods::transaction::Batch;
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
    pub(crate) fn digest(self) -> &'static str {
        match self {
            Japanese => "41961f09049bb9d03c508b1668b2a7bcdf344aaaa91bbdb8aa22402c0be218e9",
            Hd => "e5ad874d6ab9da8655702b4a9ef819fa47c838405a4ec555df3d932612c2f4cd",
            Normal => "e86b11594fde41d66541567ca3e37d17268b7dccd06a9daf6512d16ed3682610",
            Flipped => "73ffecff06360808701d4ae25bce5943c6de7383f4df5ec989c7ca5de8176968",
        }
    }
    fn dir(self) -> &'static str {
        // Keep legacy directory names stable. Give the selected button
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
    pub fn label(self) -> &'static str {
        match self {
            Japanese => "Undub",
            Normal => "PS normal",
            Flipped => "PS flipped",
            Hd => "HD textures",
        }
    }

    pub fn uninstall(self, data: &Path, prefs: Settings, old: Settings) -> Result<()> {
        let path = self.path(data);
        if !path.symlink_metadata()?.is_dir() || !self.installed(data) {
            return Err("The installed add-on changed. Reopen the game first.".into());
        }
        let mut batch = Batch::new(data);
        let mut next = prefs;
        match self {
            Japanese => {
                next.mods.japanese = false;
                if next.movie_policy == "ja" {
                    next.movie_policy = "auto";
                }
            }
            Normal if next.mods.buttons == Buttons::Normal => next.mods.buttons = Buttons::Default,
            Flipped if next.mods.buttons == Buttons::Flipped => {
                next.mods.buttons = Buttons::Default
            }
            Hd => next.mods.hd = false,
            _ => (),
        }
        next.save_in(old, data, Some(&mut batch))?;
        batch.retire(path, self.digest().into())?;
        batch.finish()?;
        Ok(())
    }

    pub fn enable(self, p: &mut Selection) {
        match self {
            Japanese => p.japanese = true,
            Hd => (), // Never enable an HD pack just by installing it.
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
fn extract_png(file: File, stage: &Path) -> Result<()> {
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
    if count != 19 {
        return Err("Incomplete texture pack".into());
    }
    Ok(())
}

// Identify the three legacy releases by digest, never filename. Their
// lengths let ordinary texture ZIPs bypass the staging copy entirely.
pub struct VerifiedAddon {
    pub kind: Addon,
    file: File,
}

pub fn inspect_extra(
    data: &Path,
    source: &Path,
    mut file: File,
    progress: &dyn Fn(u8) -> bool,
) -> Result<Option<VerifiedAddon>> {
    let seven = source
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("7z"));
    let len = file.metadata()?.len();
    if matches!(len, 515_810 | 520_276 | 540_773_265) {
        // No user-visible path. Cancellation, Back, and a failed write all
        // drop the private copy. Apply uses exactly the bytes we reviewed.
        let mut staged = tempfile::tempfile_in(data)?;
        let digest = ::mido::mods::browser::read_archive(&mut file, len, &mut staged, progress)?;
        if let Some(kind) = [Japanese, Normal, Flipped]
            .into_iter()
            .find(|a| a.digest() == digest)
        {
            return Ok(Some(VerifiedAddon { kind, file: staged }));
        }
    }
    if seven {
        return Err("Unsupported or incomplete Undub archive".into());
    }
    Ok(None)
}

impl VerifiedAddon {
    pub fn apply(&self, data: &Path, mut prefs: Settings, old: Settings) -> Result<()> {
        let mut batch = Batch::new(data);
        stage_known(data, self.file.try_clone()?, self.kind, &mut batch)?;
        self.kind.enable(&mut prefs.mods);
        prefs.save_in(old, data, Some(&mut batch))?;
        batch.finish()?;
        Ok(())
    }
}

fn install_into(
    data: &Path,
    options: Option<&Options>,
    source: &Path,
    batch: &mut Batch,
) -> Result<Option<Addon>> {
    if source.is_dir() {
        return install_textures(data, source, batch);
    }
    let meta = fs::metadata(source)?;
    if !meta.is_file() {
        return Err("Expected a file or folder".into());
    }
    if crate::community::recognized(source)? {
        crate::packages::install_into(data,options,Some(source),&[],batch)?;
        return Ok(None)
    }
    if source
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        let zip = zip::ZipArchive::new(File::open(source)?)?;
        if crate::packages::translation_layout(&zip)
            || zip
                .file_names()
                .flatten()
                .any(|n| n.rsplit('/').next() == Some("mod.toml"))
        {
            crate::packages::install_into(data, options, Some(source), &[], batch)?;
            return Ok(None);
        }
        if zip.len() > 128 {
            return install_textures(data, source, batch);
        }
    }

    match known(source)? {
        Some((file, addon)) => stage_known(data, file, addon, batch).map(Some),
        None => install_textures(data, source, batch),
    }
}
fn known(source: &Path) -> Result<Option<(File, Addon)>> {
    let mut file = File::open(source)?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    let digest = format!("{:x}", hash.finalize());
    Ok([Japanese, Normal, Flipped]
        .into_iter()
        .find(|p| p.digest() == digest)
        .map(|addon| (file, addon)))
}
pub fn install_known(data: &Path, source: &Path, key: &str, batch: &mut Batch) -> Result<Addon> {
    let (file, addon) = known(source)?.ok_or("Unsupported or incomplete mod archive")?;
    if (key == "undub" && addon != Japanese) || (key == "buttons" && addon == Japanese) {
        return Err(format!("Incorrect {key} archive").into());
    }
    stage_known(data, file, addon, batch)
}
fn stage_known(data: &Path, mut file: File, addon: Addon, batch: &mut Batch) -> Result<Addon> {
    let hash = addon.digest();
    if addon.installed(data) {
        return Ok(addon);
    }
    file.rewind()?;
    let dest = addon.path(data);
    let root = data.join("add-ons");
    fs::create_dir_all(dest.parent().unwrap())?;
    let stage = mido::mods::transaction::Staging::new(&root)?;
    if addon == Japanese {
        extract_voice(file, stage.path())?
    } else {
        extract_png(file, stage.path())?
    }
    fs::write(stage.path().join("installed.sha256"), hash)?;
    batch.promote(stage.path(), &dest, hash.into())?;
    Ok(addon)
}
fn install_textures(data: &Path, source: &Path, batch: &mut Batch) -> Result<Option<Addon>> {
    crate::packages::textures::install_into(data, source, batch)?;
    Ok(Some(Hd))
}
pub fn import(data: &Path, files: &[PathBuf]) -> Result<()> {
    let _lock = crate::saves::Session::acquire(data)?;
    let old = Settings::load(data)?;
    let mut prefs = old;
    let mut batch = Batch::new(data);
    let game = crate::setup::recalled(data);
    for file in files {
        let options = game.as_ref().map(|p| Options {
            game: p.clone(),
            data: data.to_owned(),
            prefs,
            verify: true,
            ..Default::default()
        });
        if let Some(addon) = install_into(data, options.as_ref(), file, &mut batch)? {
            addon.enable(&mut prefs.mods);
            println!("installed={addon:?}");
        }
    }
    if prefs != old {
        prefs.save_in(old, data, Some(&mut batch))?;
    }
    batch.finish()?;
    Ok(())
}

impl Selection {
    pub fn has_hd(data: &Path) -> bool {
        Hd.installed(data)
            || crate::packages::textures::Library::read(data).is_ok_and(|l| !l.packs.is_empty())
            || zakuro_core::mods::textures(data, crate::iv::TITLE).is_dir()
    }
    pub fn layers(self, data: &Path, policy: &str) -> Vec<PathBuf> {
        let root = zakuro_core::mods::dir(&Japanese.path(data), crate::iv::TITLE).join("romfs");
        let movies = policy == "ja" || policy == "auto" && self.japanese;
        [(self.japanese, "snd"), (movies, "moflex")]
            .into_iter()
            .filter(|(on, _)| *on)
            .map(|(_, name)| root.join(name))
            .collect()
    }
    // Removing an optional package outside the game must never lock the
    // player out of the settings page. Explicit CLI requests remain strict.
    pub fn available(self, data: &Path) -> Self {
        Self {
            japanese: self.japanese && Japanese.installed(data),
            hd: self.hd && Self::has_hd(data),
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
            (self.hd && !Self::has_hd(data), Hd),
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
    #[cfg(test)]
    pub fn pack(self, data: &Path) -> Result<Option<Arc<Pack>>> {
        self.pack_with(data, None, &mut Default::default(), None)
    }
    pub fn pack_with(
        self,
        data: &Path,
        profile: Option<&Rules>,
        live: &mut crate::packages::textures::Live,
        scale: Option<u32>,
    ) -> Result<Option<Arc<Pack>>> {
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
        let mut base = None;
        let mut managed = None;
        if self.hd {
            let library = crate::packages::textures::Library::read(data)?;
            if let Some(entry) = library.packs.into_iter().find(|p| p.enabled) {
                base = entry.open_with(data, profile);
                println!(
                    "texture_pack={} selected={} indexed={}",
                    entry.name,
                    entry.selected(),
                    base.as_ref().map_or(0, |p| p.counts().0)
                );
                managed = Some(entry);
            } else {
                let loose = zakuro_core::mods::textures(data, crate::iv::TITLE);
                let mut rules = rules;
                if let Some(r) = profile {
                    rules.exclude.clone_from(&r.exclude);
                }
                base = Pack::open_with(&loose, &rules)
                    .or_else(|| Pack::open_with(&Hd.path(data), &rules));
            }
        }
        let mounted = base.is_some();
        if self.buttons != Buttons::Default {
            let overlay = if self.buttons == Buttons::Normal {
                Normal
            } else {
                Flipped
            };
            let buttons = Pack::open_with(
                &overlay.path(data),
                &Rules {
                    prewarm: true,
                    ..Default::default()
                },
            )
            .ok_or("Missing button artwork")?;
            if let Some(ref mut p) = base {
                p.overlay(buttons);
            } else {
                base = Some(buttons);
            }
        }
        if let (Some(pack), Some(scale)) = (&mut base, scale) {
            anticipate(data, pack, scale);
        }
        let pack = base.map(Arc::new);
        if let Some(pack) = pack.as_ref().filter(|_| mounted) {
            live.bind(data, managed.as_ref(), pack);
        }
        Ok(pack)
    }
}

// Logos, title, Load, recurring prompts and the Tokyo atlas. Later
// sessions also use the player's actual route and party.
fn anticipate(data: &Path, pack: &mut Pack, scale: u32) {
    const START: &[u64] = &[
        0x3F50DBDF0E8A6268,
        0xE4CCB90ECAA6A03F,
        0x32349FEA846AE5B5,
        0xE9A0F9E08602FC26,
        0x4E36E9D242B0CB21,
        0x817F586EDE98CEB9,
        0xDA35C4FCC6600A06,
        0x8939FB739EB027F7,
        0x1E0791643C2EC4B4,
        0x9A8D2A27F72B5FF3,
        0xE2FED9056FF2573F,
        0x18B03949EF535153,
        0xFD2241EBB6D8FE3A,
        0x77F5CE479475184E,
        0x128D257EA47849FA,
        0xD5924893AE93A3DB,
        0xBAFBF4434CCFA97F,
        0x762B725D4DD8528B,
        0xAFEC12EB81DF244B,
        0xE2196B9B086BD9E0,
        0x39EE2DF1631E1B5A,
        0xC9D75D30CF927706,
        0x3662119B59A576C4,
        0x266B19B92B31D2BF,
    ];
    mido::mods::prewarm::anticipate(data, pack, scale, START.iter().copied());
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

#[test]
fn movie_policy_is_independent_of_voice_and_hd_is_opt_in() {
    let data = Path::new("profile");
    let mut p = Selection::default();
    Hd.enable(&mut p);
    assert!(!p.hd);
    assert!(p.layers(data, "auto").is_empty());
    assert!(p.layers(data, "ja")[0].ends_with("romfs/moflex"));
    Japanese.enable(&mut p);
    assert_eq!(p.layers(data, "auto").len(), 2);
    let voice = p.layers(data, "en");
    assert_eq!(voice.len(), 1);
    assert!(voice[0].ends_with("romfs/snd"));
}

// IV's 16-pixel grid puts A..Z together, then a..z, with punctuation
// on a different sheet. Neither cell numbers nor UVs match Apocalypse.
const fn dialogue_sheet(
    hash: u64,
    ascii: fn(u32) -> Option<u8>,
) -> zakuro_gpu::pack::DialogueSheet {
    zakuro_gpu::pack::DialogueSheet {
        hash,
        size: (512, 128),
        pitch: (16, 18),
        speaker_line: None,
        ascii,
    }
}
pub(crate) const DIALOGUE: &[zakuro_gpu::pack::DialogueSheet] = &[
    dialogue_sheet(0x128D_257E_A478_49FA, |i| match i {
        81..=90 => Some(b'0' + (i - 81) as u8),
        91..=116 => Some(b'A' + (i - 91) as u8),
        117..=142 => Some(b'a' + (i - 117) as u8),
        _ => None,
    }),
    dialogue_sheet(0x4E36_E9D2_42B0_CB21, |i| match i {
        161 => Some(b','),
        162 => Some(b'.'),
        164 => Some(b':'),
        165 => Some(b';'),
        166 => Some(b'?'),
        167 => Some(b'!'),
        196 => Some(b'\''),
        _ => None,
    }),
];
