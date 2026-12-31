use crate::{
    projection,
    settings::{Settings, ASPECTS},
    Result,
};
use std::{collections::BTreeSet, path::PathBuf};
pub const HELP: &str = "masakado    Select or reopen a verified USA .3ds, .cci or .cia file
masakado --install-mod FILE_OR_FOLDER [--install-mod FILE_OR_FOLDER ...] [--data DIR]
masakado --prepare --game FILE [--update CIA] [--dlc CIA] [--data DIR] [--mod ZIP] [--textures ZIP_OR_FOLDER]
    [--undub FILE] [--buttons ZIP] [--add-example training|payout]
masakado --game FILE [--update CIA] [--dlc CIA] [--verify] [--data DIR] [--console]
    [--no-dlc] [--no-update] [--safe-mode | --manage-mods] [--profile FILE]
    [--ui-locale en|ja|zh-Hans] [--text-locale CODE] [--show-alignment] [--neutral-limit 8|10|12] [--screen-effects original|focus|clear] [--practice-fiend NAME] [--font-rendering original|smooth] [--voice en|ja] [--movies auto|en|ja] [--hd | --no-hd] [--buttons default|normal|flipped]
    [--resolution 1..9] [--output-height 720|1080|1440|2160] [--aspect 5:3|16:10|16:9|21:9] [--no-interpolation] [--free-camera]
    [--headless --frames N] [--dump 100,200] [--clock MILLISECONDS]
    [--raw-replay INPUT | --replay INPUT] [--trace] [--fullscreen]
    --diagnose   Save a local support ZIP for this run. Use --logs to open the reports folder.
    --record NEW_FILE --data DIR    Record live guest input until exit or restart. Play with --raw-replay.
masakado --data DIR [--backup | --list-backups | --restore ID]";
#[derive(Clone, Default)]
pub struct Options {
    pub profile: Option<PathBuf>,
    pub verify: bool,
    pub practice: Option<u16>,
    pub safe_mode: bool,
    pub manage_mods: bool,
    pub prefs: Settings,
    pub game: PathBuf,
    pub addons: crate::addons::Addons,
    pub data: PathBuf,
    pub headless: bool,
    pub console: bool,
    pub replay: Option<PathBuf>,
    pub record: Option<PathBuf>,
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
    pub fn parse(mut game: Option<PathBuf>, restarting: bool) -> Result<Option<Self>> {
        use crate::saves::Operation;
        let mut args = ::mido::support::diagnostics::arguments();
        let mut movies = None;
        let mut show_alignment = false;
        let mut neutral_limit = None;
        let mut visual_fix = None;
        let mut practice = None;
        let mut smooth_fonts = None;
        let (mut no_update, mut no_dlc) = (false, false);
        let mut addons = crate::addons::Addons::default();
        let mut install = Vec::new();
        let (mut profile, mut safe_mode, mut manage_mods) = (None, false, false);
        let (mut ui, mut text) = (None, None);
        let (mut japanese, mut hd, mut buttons) = (None, None, None);
        let mut manage = None;
        let mut launch = false;
        let mut data = None;
        let mut headless = false;
        let mut console = false;
        let mut raw = false;
        let mut replay = None;
        let mut record = None;
        let mut frames = None;
        let mut clock = None;
        let mut resolution = None;
        let mut output = None;
        let mut aspect = None;
        let mut interpolate = true;
        let mut free_camera = false;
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
                Some("--safe-mode") => safe_mode = true,
                Some("--practice-fiend") => {
                    practice = Some(crate::practice::select(&value()?.to_string_lossy())?)
                }
                Some("--screen-effects") => {
                    visual_fix = Some(match value()?.to_str() {
                        Some("original") => 0,
                        Some("focus") => 1,
                        Some("clear") => 2,
                        _ => {
                            return Err("Choose original, focus or clear for screen effects".into())
                        }
                    });
                }
                Some("--neutral-limit") => {
                    neutral_limit = Some(match value()?.to_str() {
                        Some("8") => 8,
                        Some("10") => 10,
                        Some("12") => 12,
                        _ => return Err("Choose 8, 10 or 12 for the neutral limit".into()),
                    })
                }
                Some("--show-alignment") => show_alignment = true,
                Some("--font-rendering") => {
                    smooth_fonts = Some(match value()?.to_str() {
                        Some("original") => false,
                        Some("smooth") => true,
                        _ => return Err("Expected original or smooth".into()),
                    })
                }
                Some("--manage-mods") => manage_mods = true,
                Some("--profile") => profile = Some(PathBuf::from(value()?)),
                Some("--ui-locale" | "--ui") => {
                    ui = Some(crate::settings::language(
                        crate::settings::UI_LANGUAGES,
                        &value()?.to_string_lossy(),
                    )?)
                }
                Some("--text-locale" | "--text") => {
                    text = Some(crate::settings::language(
                        crate::settings::TEXT_LANGUAGES,
                        &value()?.to_string_lossy(),
                    )?)
                }
                Some("--movies" | "--movie-policy") => {
                    movies = Some(crate::settings::language(
                        crate::settings::MOVIE_POLICIES,
                        &value()?.to_string_lossy(),
                    )?)
                }
                Some("--voice" | "--voice-locale") => {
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
                Some(k @ ("--update" | "--dlc")) => addons.set(k, PathBuf::from(value()?))?,
                Some(k) if k.starts_with("--update=") || k.starts_with("--dlc=") => {
                    let (name, path) = k.split_once('=').unwrap();
                    addons.set(name, PathBuf::from(path))?;
                }
                Some("--no-dlc") => no_dlc = true,
                Some("--no-update") => no_update = true,
                Some(k) if k.starts_with("--game=") => game = Some(PathBuf::from(&k[7..])),
                Some("--game") => game = Some(PathBuf::from(value()?)),
                Some("--data") => data = Some(PathBuf::from(value()?)),
                Some("--verify") => verify = true,
                Some("--console") => console = true,
                Some("--headless") => headless = true,
                Some("--trace") => trace = true,
                Some("--fullscreen") => fullscreen = true,
                Some("--record") => crate::hid::select(&mut record, value()?.into())?,
                Some("--raw-replay" | "--replay") => {
                    if replay.is_some() {
                        return Err("Select one recording".into());
                    }
                    raw = key == "--raw-replay";
                    replay = Some(PathBuf::from(value()?));
                }
                Some("--frames") => frames = Some(value()?.to_string_lossy().parse()?),
                Some("--clock") => clock = Some(value()?.to_string_lossy().parse()?),
                Some("--output-height") => {
                    let height = value()?.to_string_lossy().parse::<u32>()?;
                    output = Some(
                        crate::settings::OUTPUTS
                            .iter()
                            .position(|&(_, h)| h == height)
                            .ok_or("Choose 720, 1080, 1440 or 2160 for the output height")?,
                    );
                }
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
                Some("--free-camera") => free_camera = true,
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
        if restarting {
            record = None;
        }
        crate::hid::validate(
            record.as_deref(),
            data.is_some(),
            !(headless || console || verify || manage_mods || replay.is_some()),
        )?;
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
        let interactive = !headless && !console && replay.is_none() && !safe_mode && !verify;
        let local =
            crate::content::local_session(interactive && frames.is_none() && record.is_none());
        if !local {
            addons.resolve(std::path::Path::new(""), false, no_update, no_dlc)?;
        }
        if verify
            && movies.is_none()
            && profile.is_none()
            && data.is_none()
            && text.is_none()
            && japanese.is_none()
            && hd.is_none()
            && buttons.is_none()
        {
            crate::iv::verify(&game)?;
            addons.check(false)?;
            return Ok(None);
        }
        let data = data.map_or_else(crate::setup::default_data, Ok)?;
        if !verify {
            crate::saves::Session::recover_mods(&data)?;
        }
        if local {
            addons.resolve(&data, true, no_update, no_dlc)?;
        }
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
        if prefs.movie_policy == "ja" && !crate::mods::Addon::Japanese.installed(&data) {
            prefs.movie_policy = "auto";
        }
        if let Some(v) = movies {
            prefs.movie_policy = v;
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
        if let Some(lang) = ui {
            prefs.ui_locale = lang;
        }
        if let Some(lang) = text {
            prefs.text_locale = lang;
        }
        if let Some(smooth) = smooth_fonts {
            prefs.smooth_fonts = smooth;
        }
        prefs.show_alignment |= show_alignment;
        if let Some(effect) = visual_fix {
            prefs.visual_fix = effect;
        }
        if let Some(n) = neutral_limit {
            prefs.neutral_limit = n;
        }
        if console {
            prefs.neutral_limit = 8;
        }
        if safe_mode {
            prefs = Settings::default();
            profile = None;
            manage_mods = false;
        }
        prefs.camera.free_camera |= free_camera;
        prefs.mods.check(&data)?;
        if prefs.movie_policy == "ja" && !crate::mods::Addon::Japanese.installed(&data) {
            return Err("Japanese movies require the Undub archive.".into());
        }
        prefs.bindings = prefs.bindings.with_buttons(prefs.mods.buttons.name());
        let mut aspect = aspect.unwrap_or(ASPECTS[prefs.aspect].1);
        fullscreen |= interactive && prefs.fullscreen();
        interpolate &= prefs.interpolation;
        let resolution = resolution.unwrap_or(if headless { 1 } else { prefs.resolution });
        if let Some(index) = output {
            prefs.output = index;
        }
        if !(1..=crate::settings::MAX_SCALE).contains(&resolution) {
            return Err("Resolution must be 1..9".into());
        }
        if console {
            aspect = projection::BASE;
            interpolate = false;
        }
        Ok(Some(Self {
            practice,
            profile,
            safe_mode,
            manage_mods,
            verify,
            prefs,
            game,
            addons,
            data,
            headless,
            console,
            replay,
            record,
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
