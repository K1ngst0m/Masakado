mod achievements;
mod addons;
mod battle;
mod book;
mod camera;
mod camp;
mod change;
mod chart;
mod community;
mod controls;
mod damage;
mod desktop;
#[path = "../engine/adapters/display.rs"]
mod display;
mod exits;
mod game;
#[path = "../engine/adapters/hid.rs"]
mod hid;
mod iv;
mod iv_art;
mod manager;
mod mapper;
mod mido;
mod mods;
mod motion;
mod options;
mod packages;
mod pages;
mod play_log;
mod practice;
mod presence;
mod projection;
mod quest;
mod quick;
mod saves;
mod settings;
mod setup;
mod shop;
mod smirk;
mod status;
mod stock;
mod targets;
mod town;
mod ui;
mod unite;
use ::mido::{i18n, presenter, scene};
use options::Options;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufWriter, Write},
    path::Path,
};
use zakuro_common::Screen;
use zakuro_core::{replay::Replay, FrameOutcome};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn developer_env(k: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(format!("MASAKADO_{k}"))
}
fn save(path: &Path, (pixels, w, h): &zakuro_core::Screen) -> Result<()> {
    let mut f = BufWriter::new(fs::File::create(path)?);
    write!(f, "P6\n{w} {h}\n255\n")?;
    for p in pixels.chunks_exact(4) {
        f.write_all(&p[..3])?
    }
    f.flush()?;
    Ok(())
}
#[path = "../engine/adapters/content.rs"]
mod content;

fn run() -> Result<()> {
    if std::env::args_os().any(|arg| arg == "--prepare") {
        return setup::prepare();
    }
    // Never open a dialog for command-line, verification or replay jobs.
    let mut o = if ::mido::support::diagnostics::arguments().next().is_none() {
        let Some(path) = setup::standalone()? else {
            return Ok(());
        };
        Options::parse(Some(path), false)?.ok_or("Missing launch options")?
    } else {
        let Some(o) = Options::parse(None, false)? else {
            return Ok(());
        };
        iv::verify(&o.game)?;
        o
    };
    ::mido::support::diagnostics::facts(&[
        ("update_selected", o.addons.update.is_some() as u64),
        ("dlc_selected", o.addons.dlc.is_some() as u64),
    ]);
    o.addons.check(false)?;
    if o.verify {
        packages::Active::load(&o)?;
        return Ok(());
    }
    // Keep the lock until guest archives and their remaining file handles close.
    let _session = saves::Session::acquire(&o.data)?;
    if let Some(id) = o.practice {
        return practice::play(o, id);
    }
    let mut awards = achievements::Session::start(&o);
    while let Some(restart) = play(&o, &mut awards)? {
        // The old guest, file handles, SDL window and renderer are now gone.
        // Keep the profile locked across the directory swap and next boot.
        if let Restart::Restore(restore) = restart {
            restore.commit(&o.data)?;
        }
        if o.record.is_some() {
            println!("Recording ended at restart");
        }
        let next = Options::parse(Some(o.game.clone()), true)?.ok_or("Missing launch options")?;
        if next.data != o.data || next.game != o.game {
            return Err("Profile or game changed during restart".into());
        }
        next.addons.check(false)?;
        o = next;
        o.manage_mods = false;
        println!("restarting");
    }
    Ok(())
}

enum Restart {
    Restore(saves::Prepared),
    Mods,
}
fn play(o: &Options, awards: &mut Option<achievements::Session>) -> Result<Option<Restart>> {
    if !o.headless && o.replay.is_none() && !o.console {
        if let Some(id) = saves::backup(&o.data)? {
            println!("startup_backup={id}");
        }
    }
    presenter::run_with_software(|renderer, startup| {
        let mut desktop = (!o.headless)
            .then(|| desktop::Desktop::new(o, renderer))
            .transpose()?;
        startup.opened(desktop.as_ref().is_some_and(|d| d.shared.is_some()));
        play_session(o, &mut desktop, startup, renderer, awards)
    })
}

fn play_session(
    o: &Options,
    desktop: &mut Option<desktop::Desktop>,
    startup: &mut presenter::Startup,
    renderer: presenter::Renderer,
    awards: &mut Option<achievements::Session>,
) -> Result<Option<Restart>> {
    let creator = desktop.as_ref().map(|d| d.canvas.texture_creator());
    let mut pictures = desktop::Pictures::default();
    let mut layer = None;
    let mut overlay = desktop::Overlay::default();
    ::mido::support::stage("load game and content");
    let mut replay = o.replay.as_deref().map(Replay::open).transpose()?;
    let clock = hid::clock(replay.as_ref(), o.clock, o.record.is_some());
    fs::create_dir_all(&o.data)?;
    let capture = o.data.join("captures");
    if !o.dump.is_empty() {
        fs::create_dir_all(&capture)?
    }
    let mut active = packages::Active::load(o)?;
    if let Some(e) = active.selection.failure() {
        log::warn!("Mods skipped: {e}");
    }
    let hardware = renderer != presenter::Renderer::Software;
    packages::textures::Library::diagnose(&o.data);
    ::mido::support::diagnostics::facts(&[("hd_textures", o.prefs.mods.hd as u64)]);
    let pack = if !hardware || o.safe_mode || active.selection.failure().is_some() {
        None
    } else {
        o.prefs.mods.pack_with(
            &o.data,
            active.textures.as_ref(),
            &mut active.live_textures,
            Some(o.resolution),
        )?
    };
    active.selection.diagnose();
    let mut s = iv::boot(
        o,
        &mut active,
        clock,
        desktop.as_ref().and_then(|d| d.shared.clone()),
        hardware,
    )?;
    if let Some(d) = desktop.as_mut() {
        d.playback.renderer(s.gpu.draws_on_gpu());
    }
    if let Some(session) = awards {
        session.boot(active.modified);
    }
    let scene = scene::Scene::begin(o.headless && o.replay.is_some(), developer_env, &mut s)?;
    let mut pcm = Sha256::new();
    let mut audio = 0;
    let mut between = 0;
    let mut trace = if o.trace {
        Some(BufWriter::new(fs::File::create(o.data.join("trace.tsv"))?))
    } else {
        None
    };
    if let Some(f) = &mut trace {
        writeln!(
            f,
            "frame\tpc\tstate\tmacca\texp\tap\tdirect\tinterpreted\tbetween\tpage\trow\tbuttons\ttouch"
        )?
    }
    // The desktop compositor samples the transfer in its native orientation.
    // Skip the extra full-size upright copies for both endpoints and screens.
    // Diagnostic and headless captures still need standalone images.
    if hardware && desktop.is_some() && !o.console {
        s.gpu.compose_transfers();
        s.gpu.prewarm_fragments(
            include_str!("../profiles/usa.fragments"),
            o.prefs.effects.mask != 0,
        );
        o.prefs
            .effects
            .install(&mut s, include_str!("../profiles/usa.layers"));
    }
    let mut ui = ui::Ui::with_pack(
        Some(&o.data),
        s.title.as_ref().filter(|_| !o.console),
        o.aspect,
        pack.clone(),
    )?;
    if pack.is_some() && o.prefs.text_locale == "en" {
        s.gpu.set_dialogue_sheets(mods::DIALOGUE);
    }
    if !o.console && o.aspect != projection::BASE {
        s.gpu.sprite_transform = Some((projection::BASE / o.aspect, projection::sprites));
    }
    if !o.console {
        s.gpu.capture_lower_sprites(zakuro_gpu::SpriteCapture {
            portrait_size: [91., 145.],
            figure_hashes: &[0x51f0_5493_e211_d426, 0x598f_ae22_2830_a12c],
        });
    }
    s.gpu.set_texture_pack(pack.clone());
    use ::mido::support::diagnostics as diag;
    diag::display(
        &s.gpu,
        o.resolution,
        o.fullscreen,
        o.safe_mode,
        o.prefs.volume,
        o.prefs.mute,
    );
    if let Some(host) = desktop.as_mut() {
        let (w, h) = host.canvas.output_size()?;
        println!("window_output={w}x{h} internal_scale={}", s.gpu.scale());
        if s.gpu.scale() < o.resolution {
            let message=format!("Rendering at {}x instead of {}x for this session. Check the renderer and graphics memory.",s.gpu.scale(),o.resolution);
            log::warn!("{message}");
            if o.frames == u64::MAX && o.replay.is_none() {
                let _ = host
                    .canvas
                    .window_mut()
                    .set_title(&format!("Masakado | {message}"));
            }
        }
    }
    diag::language("text", o.prefs.text_locale);
    diag::language("ui", o.prefs.ui_locale);
    diag::facts(&[
        ("filter", o.prefs.effects.style as u64),
        ("filter_layers", o.prefs.effects.mask as u64),
        ("smooth_fonts", o.prefs.smooth_fonts as u64),
        ("texture_pack", pack.is_some() as u64),
    ]);
    ui.localize(
        o.prefs.ui_locale,
        o.prefs.text_locale,
        std::mem::take(&mut active.ui),
        active.typeface.take(),
    );
    if let Some(d) = desktop.as_mut() {
        d.open_settings |= o.manage_mods || active.selection.failure().is_some();
        d.live_textures = active.live_textures;
        d.mod_selection = active.selection;
    }
    ui.smooth_fonts(o.prefs.smooth_fonts);
    ui.neutral_limit = o.prefs.neutral_limit;
    ui.show_alignment(o.prefs.show_alignment);
    ui.map_see_through(o.prefs.map_see_through, o.prefs.map_always_see_through);
    ui.battle_ui(o.prefs.modern_battle_ui);
    ui.crt_speed(o.prefs.crt_speed);
    ui.town_list(o.prefs.town_list);
    ui.undub = o.prefs.mods.japanese;
    ui.bindings(o.prefs.bindings);
    let mut view = game::View::read(&s.memory);
    let mut file_menu = None;
    // Only for someone actually playing, never for replays or headless jobs.
    let mut presence = (desktop.is_some() && replay.is_none() && o.record.is_none() && !o.console)
        .then(presence::Presence::from_env)
        .flatten();
    let mut controls = controls::Controls::default();
    let mut camera = controls::Camera::default();
    let mut orbit = ::mido::camera::Camera::new();
    let mut mapper = mapper::Mapper::default();
    let mut last_audio = None;
    let mut metrics = ::mido::metrics::Trace::open(
        &o.data,
        desktop.is_some() && replay.is_some() && o.frames != u64::MAX,
    )?;
    let mut timing = if desktop.is_some() && developer_env("TIMING").is_some() {
        let mut f = BufWriter::new(fs::File::create(o.data.join("timing.tsv"))?);
        writeln!(f,"frame\tpage\tbetween\tdump\tguest_us\tview_audio_us\tui_us\twork_us\tpresent_us\treserve_ms\tstarved\tskipped\tlate\tinput_us\tcompose_us\tsdl_copy_us\textra\tui_revision\taudio_gap_us\taudio_frames\tavailable_bytes\tratio_ppm\tmidpoint")?;
        Some(f)
    } else {
        None
    };
    // Keep the original framing of the logo and decoded movies. Movie
    // decoding can overlap setup of the next scene's widescreen camera.
    let layout_for = |view: &game::View, m: &zakuro_core::memory::Memory| {
        if !o.console && (matches!(view, game::View::Title { .. }) || game::movie(m)) {
            projection::BASE
        } else {
            o.aspect
        }
    };
    let mut layout = layout_for(&view, &s.memory);
    let mut restart = None;
    let mut town_return = town::Return::default();
    let mut closing = camp::Closing::default();
    let mut journal = quest::Journal::default();
    let mut toll = ui::Toll::default();
    let mut party: Option<game::View> = None;
    let mut leveled = ui::Farewell::default();
    let mut camp_seen = None;
    let mut completed = scene.start;
    let mut faults = Vec::new();
    let mut after_name = false;

    let mut recorder = hid::start(o.record.as_deref(), clock, startup)?;
    for frame in scene.start + 1..=o.frames {
        let mut started = std::time::Instant::now();
        let live = if let Some(d) = desktop.as_mut() {
            // Only the non-interactive boot sequence may be retried.
            startup.frame(frame);
            // The name prompt is followed by a film and a second 3D setup.
            // If the process dies in this transition, try a separate device
            // on next launch. Never restart a session that has received input.
            if !after_name && matches!(view, game::View::Name { phase, .. } if phase != 2) {
                after_name = true;
                ::mido::support::stage("opening after name");
            } else if after_name
                && matches!(view, game::View::Actions(_))
                && !game::movie(&s.memory)
            {
                after_name = false;
                ::mido::support::stage("opening complete");
            }
            if let Some(t) = &mut d.stages {
                *t = [0; 4];
            }
            let field = replay.is_none() && !o.console && controls::Camera::field(&view);
            let minimap = field && matches!(&view, game::View::Field(c, _) if c.local_minimap());
            let Some(mut i) = d.poll(layout, field, controls::Camera::attack(&view), minimap)?
            else {
                break;
            };
            if let Some(load) = d.state_request.take().filter(|_| {
                field
                    && recorder.is_none()
                    && !d.open_settings
                    && !d.peek
                    && !d.mapper
                    && matches!(&view,game::View::Field(c,_) if !c.open)
            }) {
                startup.interactive();
                let text = if load {
                    match quick::read(o) {
                        Err(e) => {
                            log::warn!("Could not read field state: {e}");
                            match e.to_string().as_str() {
                                "No field state saved" => "No field state saved",
                                "Different game, build or settings" => {
                                    "Different game, build or settings"
                                }
                                "Save data changed. Load cancelled." => {
                                    "Save data changed. Load cancelled."
                                }
                                _ => "Could not read field state",
                            }
                        }
                        Ok(snapshot) => {
                            ::mido::scene::restore_local(&mut s, &snapshot)?;
                            if let Some(session) = awards {
                                session.boot(true);
                            }
                            d.after_restore()?;
                            pictures = Default::default();
                            layer = None;
                            overlay = Default::default();
                            town_return = Default::default();
                            closing = Default::default();
                            journal = Default::default();
                            leveled = Default::default();
                            camp_seen = None;
                            ui.kept = false;
                            view = game::View::read(&s.memory);
                            file_menu = None;
                            controls = Default::default();
                            camera = Default::default();
                            orbit = ::mido::camera::Camera::new();
                            mapper = Default::default();
                            last_audio = None;
                            i = Default::default();
                            "Field state loaded"
                        }
                    }
                } else {
                    match quick::capture(&mut s, o) {
                        Ok(()) => "Field state saved",
                        Err(e) => {
                            log::warn!("Cannot capture field state: {e}");
                            "Could not save field state"
                        }
                    }
                };
                log::info!("{text}");
                ui.field_status(text, frame);
                started = std::time::Instant::now();
            }
            if d.scale_tap && !d.mapper && !d.peek && !d.open_settings {
                ui.toggle_minimap();
            }
            if std::mem::take(&mut d.open_settings) && replay.is_none() && !o.console {
                startup.interactive();
                d.naming(false);
                match d.pause_menu(&mut ui, o, &mut s)? {
                    settings::Exit::Resume => (),
                    settings::Exit::Quit => break,
                    settings::Exit::Restart => {
                        restart = Some(Restart::Mods);
                        break;
                    }
                    settings::Exit::Restore(name) => {
                        restart = Some(Restart::Restore(name));
                        break;
                    }
                }
                if std::mem::take(&mut d.fiends) {
                    let text = if field
                        && matches!(&view,game::View::Field(c,_) if !c.open)
                        && recorder.is_none()
                        && practice::enable_spawns(&mut s.memory)
                    {
                        if let Some(session) = awards {
                            session.boot(true);
                        }
                        "Fiend spawns enabled for this area"
                    } else {
                        "Return to the field to enable Fiends"
                    };
                    log::info!("{text}");
                    ui.field_status(text, frame);
                }
                last_audio = None;
                controls = controls::Controls::default();
                i = Default::default();
                started = std::time::Instant::now();
            }
            if replay.is_none() && (i != Default::default() || d.clicked || d.mapper) {
                startup.interactive();
            }
            d.request_sample(&mut s.gpu);
            i
        } else {
            Default::default()
        };
        let mut input = replay.as_mut().map(|r| r.input(frame - 1)).unwrap_or(live);
        if !o.raw && !o.console {
            let device = desktop.as_ref().filter(|d| !d.peek && replay.is_none());
            let pointer = device.and_then(|d| d.pointer).map(|(x, y)| {
                (
                    0.5 + (x - 0.5) * (layout / projection::WIDE).max(1.),
                    0.5 + (y - 0.5) * (projection::WIDE / layout).max(1.),
                )
            });
            let click = device
                .filter(|d| d.clicked)
                .and_then(|d| ui.hit(pointer?, d.inspect));
            let drag = pointer.filter(|_| device.is_some_and(|d| d.mouse_held));
            if device.is_some_and(|d| d.mapper) {
                input
                    .buttons
                    .insert(zakuro_core::services::hid::PadState::ZL);
            }
            let gesture =
                device.filter(|d| !d.inspect && !d.mapper && pointer.is_some() && click.is_none());
            let mapped = mapper.apply(&view, &mut input, click, drag);
            if !mapped {
                controls.apply_with_text(&view, &mut input, click, device.map_or("", |d| &d.typed));
            }
            let (dx, attack) = gesture
                .filter(|_| !mapped)
                .map_or((0., false), |d| (d.look, d.clicked));
            // The pause menu can change the mode during the session.
            let free = desktop
                .as_ref()
                .map_or(o.prefs.camera.free_camera, desktop::Desktop::free_camera);
            let field = !mapped && controls::Camera::field(&view) && input.touch.is_none();
            let motion = device.map_or(Default::default(), |d| d.motion);
            orbit.update(free, field, &input, motion);
            if free {
                camera = Default::default();
            } else {
                let turn = input.c_stick_x;
                camera.apply(&view, &mut input, turn, dx, attack);
            }
        }
        if !o.console {
            ui.watch_bars(&view);
            s.gpu.fog_backdrop = chart::fog_backdrop(&view, s.gpu.fog_backdrop);
            let page: Option<(f32, zakuro_gpu::ImmediateTransform)> = match &view {
                game::View::Battle(_) => Some((ui.action_label_y(), ui::observe_battle)),
                // The first battle caption arrives while the outgoing placement
                // grid is still on screen. Move it before the party returns.
                game::View::RosterExit { sheet, .. } if sheet.summoning() => {
                    Some((ui.action_label_y(), |y, regs, vs, vertices| {
                        projection::sheet_footer(y, regs, vs, vertices);
                        ui::observe_battle(y, regs, vs, vertices);
                    }))
                }
                game::View::RosterExit { sheet, .. } if sheet.plain() => {
                    Some((o.aspect, projection::profile::<false>))
                }
                game::View::RosterExit { .. } => Some((o.aspect, projection::sheet_footer)),
                game::View::Field(..) => Some((o.aspect, ui::observe_field)),
                game::View::Hidden | game::View::Actions(_) | game::View::Choice { .. } => {
                    Some((o.aspect, ui::observe_dialogue))
                }
                game::View::Mido(v) if v.topics() => Some((o.aspect, ui::observe_dialogue)),
                game::View::Shop(v) if v.equipment => Some((o.aspect, projection::outfit::<true>)),
                game::View::Shop(v) if v.fitting => Some((o.aspect, projection::outfit::<false>)),
                game::View::Level(_) | game::View::Allot(..) => Some((o.aspect, projection::level)),
                view if ui::growth_sheet(view) => Some((o.aspect, projection::lesson)),
                game::View::Book(_) => Some((o.aspect, projection::profile::<true>)),
                _ if ui::sheet(&view)
                    || matches!(&view, game::View::Mido(v) if v.tag == "fusion_open") =>
                {
                    Some((o.aspect, projection::profile::<false>))
                }
                _ => None,
            };
            // The speech box can be on any of them.
            let aspect = if matches!(view, game::View::Title { .. }) {
                projection::BASE
            } else {
                o.aspect
            };
            ui::set_page(page);
            // A page that scales the box itself needs it as the game has it.
            let speech = if ui::scales_speech(&view) {
                projection::BASE
            } else {
                aspect
            };
            s.gpu.immediate_transform = Some((speech, ui::upper_screen));
            s.recompiled.as_mut().unwrap().plugin_state().unwrap().0[0] =
                u64::from(aspect.to_bits());
        }
        if let Some(recorder) = &mut recorder {
            recorder.record(input);
        }
        s.set_input(input);
        let input_us = timing.as_ref().map_or(0, |_| started.elapsed().as_micros());
        let outcome = s.run_frame();
        let guest_end = std::time::Instant::now();
        if outcome != FrameOutcome::Completed {
            return Err(format!("{outcome:?} at {frame}").into());
        }
        if let Some(k) = s.keyboard_request() {
            s.answer_keyboard("Flynn", k.buttons.len().saturating_sub(1))
        }
        completed = frame;
        if !o.console || o.trace {
            view.refresh(&s.memory, &mut file_menu);
            if let Some(session) = awards {
                session.tick(&view, &s.memory);
            }
            town_return.settle(&mut view, &s.memory, frame);
            ui.kept = closing.settle(&mut view, &s.memory, frame);
            ui.glide = journal.settle(&mut view, &s.memory);
            ui.parting = camp::parting(&view, &s.memory);
            ui.arriving = camp::arriving(&view, &s.memory);
            leveled.settle(&mut view, frame);
            if camp::open(&s.memory) {
                camp_seen = Some(frame);
            }
            if let Some(d) = desktop.as_mut().filter(|_| replay.is_none() && !o.console) {
                d.naming(matches!(view, game::View::Name { phase: 2, .. }));
            }
            mapper.sync(&mut view);
            if let Some(p) = &mut presence {
                p.update(&view);
            }
            layout = layout_for(&view, &s.memory);
            if !o.console {
                s.gpu.omit_sprites(camp::omitted(&s.memory));
                let shown = toll.sample(&view, &s.memory, frame);
                ui.toll = shown.as_ref().map(|(_, way)| *way);
                party = shown.map(|(view, _)| view);
                ui.inspect(
                    frame,
                    &view,
                    desktop.as_ref().is_some_and(|d| d.inspect),
                    input.buttons,
                );
                let view = party.as_ref().unwrap_or(&view);
                if let Some(title) = s.title.as_ref() {
                    ui.prepare(title, view, &s.memory, frame)
                }
            }
        }
        let current = s.memory.fault_summary();
        if current != faults {
            if current.len() != faults.len() {
                eprintln!("fault_frame={frame} faults={current:?}");
            }
            faults = current;
        }
        between += s.shows_between() as u64;
        if let Some(f) = &mut trace {
            let state = s.memory.plain_read32(0x43e2ac).unwrap_or_default();
            let read = |off| {
                if (0x08000000..0x10000000).contains(&state) {
                    s.memory.plain_read32(state + off).unwrap_or_default()
                } else {
                    0
                }
            };
            writeln!(
                f,
                "{frame}\t{:08x}\t{state:08x}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:x}\t{:?}",
                s.cpu.current_pc(),
                read(0x8c),
                read(0xc0),
                read(0x9870),
                s.recompiled_instructions,
                s.interpreted_instructions,
                s.shows_between() as u8,
                view.tag().0,
                view.tag().1,
                input.buttons.bits(),
                input.touch
            )?;
        }
        let samples = s.take_audio();
        audio += samples.len();
        if let Some(d) = desktop.as_mut() {
            d.update_rate(
                !o.raw && !o.console && replay.is_none(),
                !o.raw && !o.console && view.fast_forward(input.buttons),
            )?;
            d.push_audio(&samples)?;
        }
        if o.headless || o.trace {
            for sample in samples.as_flattened() {
                pcm.update(sample.to_le_bytes());
            }
        }
        let dump = o.dump.contains(&frame);
        let audio_end = std::time::Instant::now();
        let mut ui_us = 0;
        if desktop
            .as_mut()
            .map_or(!o.console && dump, |d| d.draw_frame(started, dump))
        {
            let peek = desktop.as_ref().is_some_and(|d| d.peek);
            if !peek && !o.console {
                let view = party.as_ref().unwrap_or(&view);
                ui.impact_frame(view, &mut s);
                if let Some(d) = &desktop {
                    ui.density(d.density(layout));
                }
                ui.update(
                    view,
                    frame,
                    desktop.as_ref().and_then(|d| d.gamepad()).or_else(|| {
                        developer_env("TEST_GAMEPAD").map(|_| desktop::Legends::default())
                    }),
                );
            }
            ui_us = audio_end.elapsed().as_micros();
            let aspect = layout;
            // The game takes a moment to bring the scene back after Camp.
            let melt = camp_seen.filter(|seen| frame - seen < 60).map(|_| frame);
            let native = (!peek && !o.console && !ui.blank()).then_some(&ui);
            if dump && !o.console {
                if let Some(d) = desktop.as_mut() {
                    d.capture = Some(capture.join(format!("screen-{frame}.ppm")))
                }
            }
            let rendered = if !peek && !o.console {
                match desktop.as_mut() {
                    Some(d) => {
                        let creator = creator.as_ref().unwrap();
                        let shown =
                            d.compose(&mut s, creator, &mut pictures, native, aspect, melt, false)?;
                        if shown && d.sample_due() && s.gpu.next_sample() {
                            // The additional presentation shares a guest tick with
                            // the preceding frame. Capture it separately for motion QA.
                            if dump && developer_env("DUMP_EXTRA").is_some() {
                                d.capture = Some(capture.join(format!("extra-{frame}.ppm")));
                            }
                            d.compose(&mut s, creator, &mut pictures, native, aspect, melt, true)?;
                        }
                        shown
                    }
                    None => false,
                }
            } else {
                false
            };
            if !rendered {
                let picture = if peek {
                    s.upright_screen(Screen::Bottom, false)
                        .unwrap_or_else(|| s.read_screen_scaled(Screen::Bottom))
                } else {
                    s.upright_screen(Screen::Top, s.shows_between())
                        .or_else(|| s.upright_screen(Screen::Top, false))
                        .unwrap_or_else(|| s.read_screen_scaled(Screen::Top))
                };
                if desktop.is_none() && !o.console && dump {
                    let path = capture.join(format!("screen-{frame}.ppm"));
                    if peek {
                        save(&path, &picture)?
                    } else {
                        let out = ui.capture(&picture, o.aspect, layout);
                        let (w, h) = (out.width(), out.height());
                        save(&path, &(std::sync::Arc::new(out.take()), w, h))?;
                    }
                }
                if let Some(d) = desktop.as_mut() {
                    d.draw(
                        creator.as_ref().unwrap(),
                        &mut layer,
                        &mut overlay,
                        [&mut pictures.held, &mut pictures.cover],
                        &mut pictures.glass,
                        native,
                        &picture.0,
                        picture.1,
                        picture.2,
                        if peek { 4. / 3. } else { aspect },
                    )?;
                }
            }
        }
        if o.console && o.dump.contains(&frame) {
            for (name, screen) in [("top", Screen::Top), ("bottom", Screen::Bottom)] {
                save(
                    &capture.join(format!("{name}-{frame}.ppm")),
                    &s.read_screen_scaled(screen),
                )?;
            }
        }
        if desktop.is_some() && !o.console {
            s.gpu.stage_replacements();
        }
        scene.finish_frame(&o.data, &mut s, frame)?;
        if let Some(d) = desktop.as_mut() {
            if let Some(trace) = &mut metrics {
                use ::mido::metrics::{Scene, Tick};
                use game::View;
                let scene = match &view {
                    _ if game::movie(&s.memory) => Scene::Movie,
                    View::Field(chart, _) if chart.city() => Scene::World,
                    View::Field(..) => Scene::Field,
                    View::Battle(_) | View::Choice { battle: true, .. } => Scene::Combat,
                    View::Mido(_) | View::Scan(_) | View::Book(_) => Scene::Fusion,
                    View::Title { .. } | View::Files { saving: false, .. } => Scene::Boot,
                    View::Actions(_) | View::Choice { .. } => Scene::Dialogue,
                    View::Hidden => Scene::Other,
                    _ => Scene::Menu,
                };
                trace.record(
                    Tick {
                        frame,
                        scene,
                        between: s.shows_between(),
                        dump,
                        start: started,
                        guest_end,
                    },
                    &d.playback,
                    d.presented,
                )?;
            }
            if let Some(f) = &mut timing {
                let (work, submit, reserve, starved, skipped) = d.timing();
                let [compose, copy, extra, revision] = d.stages.unwrap_or_default();
                let guest = (guest_end - started).as_micros().saturating_sub(input_us);
                let view_audio = (audio_end - guest_end).as_micros();
                let gap = if samples.is_empty() {
                    0
                } else {
                    last_audio
                        .replace(audio_end)
                        .map_or(0, |prev| audio_end.duration_since(prev).as_micros())
                };
                let (available, ratio) = d.audio_timing();
                writeln!(
                    f,
                    concat!(
                        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                        "\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}"
                    ),
                    frame,
                    view.tag().0,
                    s.shows_between() as u8,
                    dump as u8,
                    guest,
                    view_audio,
                    ui_us,
                    work,
                    submit,
                    reserve,
                    starved,
                    skipped,
                    d.late,
                    input_us,
                    compose,
                    copy,
                    extra,
                    revision,
                    gap,
                    samples.len(),
                    available,
                    ratio,
                    d.midpoint() as u8
                )?;
            }
            d.pace(
                matches!(view, game::View::Hidden),
                (!dump).then_some(audio_end - started),
            )
        }
    }
    if let Some(trace) = metrics {
        trace.finish()?;
    }
    if let Some(t) = &mut timing {
        t.flush()?
    }
    if let Some(t) = &mut trace {
        t.flush()?
    }
    if let Some(h) = &mut s.hints {
        h.save()
    }
    if let Some(d) = desktop.as_ref() {
        d.summary();
    }
    ::mido::metrics::texture_summary(pack.as_deref());
    let stats = &s.recompiled.as_mut().unwrap().plugin_state().unwrap().0;
    println!("completed={} raw={} direct={} interpreted={} unmapped={} interpolated={between} cameras={} projections={} audio_samples={audio} pcm_sha256={}",completed,o.raw,s.recompiled_instructions,s.interpreted_instructions,s.memory.fault_summary().len(),stats[1],stats[2],if o.headless||o.trace{format!("{:x}",pcm.finalize())}else{"off".to_string()});
    if s.recompiled_instructions == 0
        && restart.is_none()
        && (o.headless || completed > scene.start)
    {
        return Err("No direct execution".into());
    }
    Ok(restart)
}
fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    ::mido::support::run("Masakado", env!("CARGO_PKG_VERSION"), run);
}
