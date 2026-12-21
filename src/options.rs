use crate::{
    projection,
    settings::{Settings, ASPECTS},
    Result,
};
use std::{collections::BTreeSet, env, path::PathBuf};
pub const HELP: &str = "masakado    Select or reopen a verified USA .3ds or .cci file
masakado --install-mod ARCHIVE [--install-mod ARCHIVE ...] [--data DIR]
masakado --prepare --game FILE [--data DIR]
masakado --game FILE [--verify] [--data DIR] [--console]
    [--voice en|ja] [--hd | --no-hd] [--buttons default|normal|flipped]
    [--resolution 1..4] [--aspect 5:3|16:10|16:9|21:9] [--no-interpolation]
    [--headless --frames N] [--dump 100,200] [--clock MILLISECONDS]
    [--raw-replay INPUT | --replay INPUT] [--trace] [--fullscreen]
masakado --data DIR [--backup | --list-backups | --restore ID]";
pub struct Options {
    pub prefs: Settings,
    pub game: PathBuf,
    pub data: PathBuf,
    pub headless: bool,
    pub console: bool,
    pub replay: Option<PathBuf>,
    pub raw: bool,
    pub frames: u64,
    pub clock: Option<u64>,
    pub resolution: u32,
    pub aspect: f32,
    pub interpolate: bool,
    pub dump: BTreeSet<u64>,
    pub trace: bool,
    pub fullscreen: bool,
}
impl Options {
    pub fn parse(mut game: Option<PathBuf>) -> Result<Option<Self>> {
        use crate::saves::Operation;
        let mut args = env::args_os().skip(1);
        let mut install = Vec::new();
        let (mut japanese, mut hd, mut buttons) = (None, None, None);
        let mut manage = None;
        let mut launch = false;
        let mut data = None;
        let mut headless = false;
        let mut console = false;
        let mut raw = false;
        let mut replay = None;
        let mut frames = None;
        let mut clock = None;
        let mut resolution = None;
        let mut aspect = None;
        let mut interpolate = true;
        let mut verify = false;
        let mut trace = false;
        let mut fullscreen = false;
        let mut dump = BTreeSet::new();
        while let Some(key) = args.next() {
            let mut value = || {
                args.next()
                    .ok_or_else(|| format!("Missing value for {}", key.to_string_lossy()))
            };
            if !matches!(
                key.to_str(),
                Some("--backup" | "--list-backups" | "--restore" | "--data" | "--install-mod")
            ) {
                launch = true;
            }
            match key.to_str() {
                Some("--backup" | "--list-backups" | "--restore") => {
                    if manage.is_some() {
                        return Err("Select one save operation".into());
                    }
                    manage = Some(if key == "--backup" {
                        Operation::Backup
                    } else if key == "--list-backups" {
                        Operation::List
                    } else {
                        Operation::Restore(value()?.to_string_lossy().into_owned())
                    });
                }
                Some("--install-mod") => install.push(PathBuf::from(value()?)),
                Some("--voice") => {
                    japanese = Some(match value()?.to_str() {
                        Some("en") => false,
                        Some("ja") => true,
                        _ => return Err("Expected en or ja".into()),
                    })
                }
                Some("--hd") => hd = Some(true),
                Some("--no-hd") => hd = Some(false),
                Some("--buttons") => {
                    buttons = Some(crate::mods::Buttons::parse(&value()?.to_string_lossy())?)
                }
                Some("--game") => game = Some(PathBuf::from(value()?)),
                Some("--data") => data = Some(PathBuf::from(value()?)),
                Some("--verify") => verify = true,
                Some("--console") => console = true,
                Some("--headless") => headless = true,
                Some("--trace") => trace = true,
                Some("--fullscreen") => fullscreen = true,
                Some("--raw-replay" | "--replay") => {
                    if replay.is_some() {
                        return Err("Select one recording".into());
                    }
                    raw = key == "--raw-replay";
                    replay = Some(PathBuf::from(value()?));
                }
                Some("--frames") => frames = Some(value()?.to_string_lossy().parse()?),
                Some("--clock") => clock = Some(value()?.to_string_lossy().parse()?),
                Some("--resolution") => resolution = Some(value()?.to_string_lossy().parse()?),
                Some("--aspect") => {
                    let arg = value()?;
                    aspect = Some(
                        ASPECTS
                            .iter()
                            .find(|r| Some(r.0) == arg.to_str())
                            .ok_or("Unknown aspect")?
                            .1,
                    );
                }
                Some("--no-interpolation") => interpolate = false,
                Some("--dump") => {
                    for s in value()?.to_string_lossy().split(',') {
                        dump.insert(s.parse()?);
                    }
                }
                Some("--help" | "-h") => {
                    println!("{HELP}");
                    std::process::exit(0)
                }
                _ => return Err(format!("Unexpected argument {key:?}\n{HELP}").into()),
            }
        }
        if !install.is_empty() {
            if launch || manage.is_some() {
                return Err("Install mods separately from launching or managing saves".into());
            }
            crate::mods::import(&data.map_or_else(crate::setup::default_data, Ok)?, &install)?;
            return Ok(None);
        }
        if let Some(operation) = manage {
            if launch {
                return Err("Use save operations separately from game options".into());
            }
            crate::saves::manage(&data.ok_or("Choose a profile with --data DIR")?, operation)?;
            return Ok(None);
        }
        if headless && frames.is_none() {
            return Err("Headless runs require --frames".into());
        }
        if (replay.is_some() || headless) && data.is_none() {
            return Err("Supply an isolated --data for automated runs".into());
        }
        if replay.is_some() && clock.is_some() {
            return Err("Replay supplies its own clock".into());
        }
        let game = game.ok_or(HELP)?;
        if verify {
            crate::iv::verify(&game)?;
            return Ok(None);
        }
        let data = data.map_or_else(crate::setup::default_data, Ok)?;
        let interactive = !headless && !console && replay.is_none();
        let mut prefs = if interactive {
            Settings::load(&data).unwrap_or_else(|e| {
                log::warn!("Cannot load settings: {e}");
                Settings::default()
            })
        } else {
            Settings::default()
        };
        let available = prefs.mods.available(&data);
        if available != prefs.mods {
            log::warn!("Some selected mods are missing. Only installed mods will be loaded.");
            prefs.mods = available;
        }
        if let Some(v) = japanese {
            prefs.mods.japanese = v
        }
        if let Some(v) = hd {
            prefs.mods.hd = v
        }
        if let Some(v) = buttons {
            prefs.mods.buttons = v
        }
        prefs.mods.check(&data)?;
        prefs.bindings = prefs.bindings.with_buttons(prefs.mods.buttons.name());
        let mut aspect = aspect.unwrap_or(ASPECTS[prefs.aspect].1);
        fullscreen |= interactive && prefs.fullscreen();
        interpolate &= prefs.interpolation;
        let resolution = resolution.unwrap_or(if headless { 1 } else { prefs.resolution });
        if !(1..=4).contains(&resolution) {
            return Err("Resolution must be 1..4".into());
        }
        if console {
            aspect = projection::BASE;
            interpolate = false;
        }
        Ok(Some(Self {
            prefs,
            game,
            data,
            headless,
            console,
            replay,
            raw,
            frames: frames.unwrap_or(u64::MAX),
            clock,
            resolution,
            aspect,
            interpolate,
            dump,
            trace,
            fullscreen,
        }))
    }
}
