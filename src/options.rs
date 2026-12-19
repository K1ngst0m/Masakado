use crate::{
    projection,
    settings::{Settings, ASPECTS},
    Result,
};
use std::{collections::BTreeSet, env, path::PathBuf};
pub const HELP: &str = "masakado --game FILE [--verify] [--data DIR] [--console]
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
    pub verify: bool,
    pub dump: BTreeSet<u64>,
    pub trace: bool,
    pub fullscreen: bool,
}
impl Options {
    pub fn parse() -> Result<Option<Self>> {
        use crate::saves::Operation;
        let mut args = env::args_os().skip(1);
        let mut manage = None;
        let mut launch = false;
        let mut game = None;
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
                Some("--backup" | "--list-backups" | "--restore" | "--data")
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
        let data = data
            .or_else(|| env::var_os("RECOMPLAUNCHER_DATA").map(PathBuf::from))
            .or_else(|| {
                env::var_os("XDG_DATA_HOME")
                    .map(PathBuf::from)
                    .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
                    .map(|p| p.join("masakado"))
            })
            .ok_or("Supply --data")?;
        let interactive = !headless && !console && replay.is_none() && !verify;
        let prefs = if interactive {
            Settings::load(&data).unwrap_or_else(|e| {
                log::warn!("Cannot load settings: {e}");
                Settings::default()
            })
        } else {
            Settings::default()
        };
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
            game: game.ok_or(HELP)?,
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
            verify,
            dump,
            trace,
            fullscreen,
        }))
    }
}
