//! Standalone selection follows Dagda's preferences.rs. RecompLauncher
//! preparation runs independently, before the profile or saves are opened.
use crate::{iv, Result};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};
use toml_edit::{value, DocumentMut};

pub fn default_data() -> Result<PathBuf> {
    let path = |key| {
        env::var_os(key)
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
    };
    if let Some(data) = path("RECOMPLAUNCHER_DATA") {
        return Ok(data);
    }
    let root = if cfg!(windows) {
        path("APPDATA").or_else(|| path("LOCALAPPDATA"))
    } else if cfg!(target_os = "macos") {
        path("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        path("XDG_DATA_HOME")
            .filter(|p| p.is_absolute())
            .or_else(|| path("HOME").map(|home| home.join(".local/share")))
    };
    Ok(root.ok_or("Supply --data")?.join("masakado"))
}

fn stage(data: &Path, contents: &str) -> Result<tempfile::NamedTempFile> {
    fs::create_dir_all(data)?;
    let mut tmp = tempfile::NamedTempFile::new_in(data)?;
    tmp.write_all(contents.as_bytes())?;
    tmp.as_file().sync_all()?;
    Ok(tmp)
}

pub(crate) fn recalled(data: &Path) -> Option<PathBuf> {
    let raw = fs::read_to_string(data.join("game.toml")).ok()?;
    let doc = raw.parse::<DocumentMut>().ok()?;
    let game = PathBuf::from(doc.get("path")?.as_str()?);
    (game.is_absolute() && game.is_file()).then_some(game)
}

fn pick() -> Result<Option<PathBuf>> {
    let sdl = sdl3::init()?;
    let _video = sdl.video()?;
    pick_file(
        &mut sdl.event_pump()?,
        "Shin Megami Tensei IV (USA)",
        "3ds;cci;cia",
    )
}
pub(crate) fn pick_file(
    events: &mut sdl3::EventPump,
    name: &str,
    pattern: &str,
) -> Result<Option<PathBuf>> {
    use sdl3::dialog::{show_open_file_dialog, DialogError, DialogFileFilter};
    use std::sync::mpsc::{channel, RecvTimeoutError};
    let (tx, rx) = channel();
    let callback: sdl3::dialog::DialogCallback = Box::new(move |result, _| {
        let _ = tx.send(match result {
            Ok(paths) => Ok(paths.into_iter().find(|p| !p.as_os_str().is_empty())),
            Err(DialogError::Canceled) => Ok(None),
            Err(e) => Err(e.to_string()),
        });
    });
    if pattern.is_empty() {
        sdl3::dialog::show_open_folder_dialog(None::<PathBuf>, false, None, callback);
    } else {
        show_open_file_dialog(
            &[
                DialogFileFilter { name, pattern },
                DialogFileFilter {
                    name: "All files",
                    pattern: "*",
                },
            ],
            None::<PathBuf>,
            false,
            None,
            callback,
        )
        .map_err(|e| e.to_string())?;
    }
    loop {
        events.pump_events();
        match rx.recv_timeout(std::time::Duration::from_millis(25)) {
            Ok(result) => return Ok(result?),
            Err(RecvTimeoutError::Disconnected) => return Err("File picker disconnected".into()),
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

pub fn standalone() -> Result<Option<(PathBuf, Vec<u8>)>> {
    select(&default_data()?, pick, iv::verify)
}

fn select(
    data: &Path,
    picker: impl FnOnce() -> Result<Option<PathBuf>>,
    verify: impl Fn(&Path) -> Result<Vec<u8>>,
) -> Result<Option<(PathBuf, Vec<u8>)>> {
    if let Some(path) = recalled(data) {
        if let Ok(code) = verify(&path) {
            return Ok(Some((path, code)));
        }
    }
    let Some(game) = picker()? else {
        return Ok(None);
    };
    let path = std::path::absolute(game)?;
    let code = verify(&path).map_err(|e| {
        format!(
            "Choose your decrypted USA copy of Shin Megami Tensei IV (.3ds, .cci or .cia).\n{e}"
        )
    })?;
    let mut doc = DocumentMut::new();
    doc["path"] = value(path.to_str().ok_or("Invalid game filename")?);
    stage(data, &doc.to_string())?.persist(data.join("game.toml"))?;
    Ok(Some((path, code)))
}

pub fn prepare() -> Result<()> {
    let (mut game, mut data) = (None, None);
    let mut addons = crate::addons::Addons::default();
    let mut optional = Vec::new();
    let mut extras = Vec::new();
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let text = arg.to_str().ok_or("Invalid setup option")?;
        if text == "--prepare" {
            continue;
        }
        let (key, path) = match text.split_once('=') {
            Some((key, path)) => (key, PathBuf::from(path)),
            None => (text, PathBuf::from(args.next().unwrap_or_default())),
        };
        match key {
            "--game" => game = Some(path),
            "--update" | "--dlc" => addons.set(key, path)?,
            "--mod" | "--textures" | "--undub" | "--buttons" => {
                if !path.as_os_str().is_empty() {
                    optional.push((key[2..].to_string(), path));
                }
            }
            "--add-example" if !path.as_os_str().is_empty() => {
                extras.push(path.to_string_lossy().into_owned())
            }
            "--data" if !path.as_os_str().is_empty() => data = Some(path),
            _ => return Err(format!("Unknown or incomplete setup option {key}").into()),
        }
    }
    println!("progress 0.05 Checking Shin Megami Tensei IV (USA)");
    let result = game
        .as_deref()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| {
            Box::<dyn std::error::Error>::from("Choose a decrypted USA .3ds, .cci or .cia file.")
        })
        .and_then(iv::verify);
    if let Err(e) = result {
        let line = e.to_string().replace(['\r', '\n'], " ");
        println!("wrong-input game {line}");
        return Err(line.into());
    }
    let data = data.map_or_else(default_data, Ok)?;
    addons.check(true)?;
    let _lock = crate::saves::Session::lock(&data)?;
    let mut batch = ::mido::mods::transaction::Batch::new(&data);
    if !optional.is_empty() || !extras.is_empty() {
        let old = crate::settings::Settings::load(&data)?;
        let mut next = old;
        let mut archive = None;
        for (key, path) in optional {
            println!("progress 0.40 Reading {key}");
            let result = match key.as_str() {
                "textures" => {
                    crate::packages::textures::install_into(&data, &path, &mut batch).map(|_| None)
                }
                "mod" if archive.is_none() => {
                    archive = Some(path);
                    continue;
                }
                "mod" => Err("Choose one mod ZIP per setup.".into()),
                _ => crate::mods::install_known(&data, &path, &key, &mut batch).map(Some),
            };
            match result {
                Ok(Some(addon)) => addon.enable(&mut next.mods),
                Ok(None) => {}
                Err(e) => {
                    println!(
                        "wrong-input {key} {}",
                        e.to_string().replace(['\r', '\n'], " ")
                    );
                    return Err(e);
                }
            }
        }
        if archive.is_some() || !extras.is_empty() {
            let options = crate::Options {
                prefs: next,
                game: game.ok_or("Missing game")?,
                data: data.clone(),
                verify: true,
                ..Default::default()
            };
            if let Err(e) = crate::packages::install_into(
                &data,
                Some(&options),
                archive.as_deref(),
                &extras,
                &mut batch,
            ) {
                println!(
                    "wrong-input mod {}",
                    e.to_string().replace(['\r', '\n'], " ")
                );
                return Err(e);
            }
        }
        if old != next {
            next.save_in(old, &data, Some(&mut batch))?;
        }
    }
    let receipt = format!(
        "{{\"version\":\"{}\",\"usa\":\"{}\"}}\n",
        env!("CARGO_PKG_VERSION"),
        iv::CODE
    );
    batch.publish(&data.join("setup.json"), stage(&data, &receipt)?)?;
    batch.finish()?;
    println!("progress 1 Ready");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify(path: &Path) -> Result<Vec<u8>> {
        let code = fs::read(path)?;
        if code != b"valid" {
            return Err("Wrong input".into());
        }
        Ok(code)
    }

    #[test]
    fn first_run_cancel_or_bad_input_never_creates_a_profile() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let data = temp.path().join("profile");
        assert!(select(&data, || Ok(None), verify)?.is_none());
        let bad = temp.path().join("broken.3ds");
        fs::write(&bad, "bad")?;
        assert!(select(&data, || Ok(Some(bad)), verify).is_err());
        assert!(!data.exists());
        Ok(())
    }

    #[test]
    fn stale_or_replaced_game_reopens_picker_without_overwriting_on_cancel() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let data = temp.path().join("profile");
        let a = temp.path().join("真 IV.3ds");
        let b = temp.path().join("new copy.cci");
        fs::write(&a, "valid")?;
        select(&data, || Ok(Some(a.clone())), verify)?;
        assert_eq!(
            select(&data, || panic!("unnecessary picker"), verify)?,
            Some((a.clone(), b"valid".to_vec()))
        );
        let stored = fs::read(data.join("game.toml"))?;
        fs::write(&a, "wrong game")?;
        assert!(select(&data, || Ok(None), verify)?.is_none());
        assert_eq!(fs::read(data.join("game.toml"))?, stored);
        fs::remove_file(a)?;
        fs::write(&b, "valid")?;
        select(&data, || Ok(Some(b.clone())), verify)?;
        assert_eq!(recalled(&data), Some(b));
        assert_eq!(fs::read_dir(data)?.count(), 1);
        Ok(())
    }
}
