use crate::{projection, Result};
use std::{collections::BTreeSet, env, path::PathBuf};
pub const HELP: &str = "masakado --game FILE [--verify] [--data DIR] [--console]
    [--resolution 1..4] [--aspect 5:3|16:10|16:9|21:9] [--no-interpolation]
    [--headless --frames N] [--dump 100,200] [--clock MILLISECONDS]
    [--raw-replay INPUT | --replay INPUT] [--trace] [--fullscreen]";
pub struct Options {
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
    pub fn parse() -> Result<Self> {
        let mut args = env::args_os().skip(1);
        let mut game = None;
        let mut data = None;
        let mut headless = false;
        let mut console = false;
        let mut raw = false;
        let mut replay = None;
        let mut frames = None;
        let mut clock = None;
        let mut resolution = None;
        let mut aspect = projection::TALL;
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
            match key.to_str() {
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
                    aspect = match value()?.to_str() {
                        Some("5:3") => projection::BASE,
                        Some("16:10") => projection::TALL,
                        Some("16:9") => projection::WIDE,
                        Some("21:9") => projection::ULTRA,
                        _ => return Err("Unknown aspect".into()),
                    }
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
        let resolution = resolution.unwrap_or(if headless { 1 } else { 3 });
        if !(1..=4).contains(&resolution) {
            return Err("Resolution must be 1..4".into());
        }
        if console {
            aspect = projection::BASE;
            interpolate = false;
        }
        Ok(Self {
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
        })
    }
}
