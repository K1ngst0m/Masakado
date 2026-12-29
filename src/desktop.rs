use crate::{Options, Result};
pub mod bindings;
mod menu;
use crate::ui::Kind;
use mido::presenter::{self, viewport};
/// The lines and dots that show through a page.
#[derive(Default)]
pub struct Glass<'a> {
    // How much of them shows where, of the page on show.
    mask: Option<Texture<'a>>,
    revision: u64,
    // They are put together here, and then lit up in the window.
    stage: Option<Texture<'a>>,
}

#[derive(Default)]
pub struct Pictures<'a> {
    pub sharp: Faces<'a>,
    pub held: Overlay<'a>,
    pub cover: Overlay<'a>,
    pub glass: Glass<'a>,
    details: Overlay<'a>,
    composed: Option<presenter::FrameTexture<'a>>,
    // The pictures before the scene behind Camp changed, the upper one last.
    melting: [Option<presenter::FrameTexture<'a>>; 3],
    melt: Melt,
    // The picture of a page the game has begun to close, and how it is laid
    // out. It stays until that page has gone.
    kept: Option<presenter::FrameTexture<'a>>,
    keeping: Option<Vec<crate::ui::Region>>,
    regions: Vec<crate::ui::Region>,
}

/// Camp has a frozen picture of the scene behind it, darkened. As it closes
/// the game lights that up in a few steps, and then puts the scene in its
/// place at once. Both go smoothly here: the picture before lies over the one
/// after, and fades. So does someone who stood before it, whom the game takes
/// away from one picture to the next.
#[derive(Default)]
struct Melt {
    before: zakuro_gpu::Backdrop,
    // The squares have just gone. The next picture is the first without.
    cleared: bool,
    // When the scene took over, when its frozen picture lit up, and when
    // someone left it. The first may come before the second is over.
    since: [Option<u64>; 3],
}

impl Melt {
    /// Someone has gone just before the next one comes.
    const STEPS: [f32; 3] = [14., 14., 12.];

    /// Call it with what every new picture has. The last one is to be kept in
    /// the place it returns.
    fn sample(&mut self, now: zakuro_gpu::Backdrop, tick: Option<u64>) -> Option<usize> {
        let before = std::mem::replace(&mut self.before, now);
        let cleared = std::mem::take(&mut self.cleared);
        let Some(tick) = tick else {
            self.since = [None; 3];
            return None;
        };
        let thawed = before.frozen && !now.frozen;
        self.cleared = before.frozen && now.frozen && before.tiles > 1 && now.tiles <= 1;
        let left = before.frozen && now.frozen && before.figure && !now.figure;
        let place = match (thawed, cleared, left) {
            (true, ..) => 0,
            (_, true, _) => 1,
            (.., true) => 2,
            _ => return None,
        };
        self.since[place] = Some(tick);
        Some(place)
    }

    /// How much of a kept picture is still there.
    fn left(&self, place: usize, tick: Option<u64>, extra: bool) -> f32 {
        let Some((since, tick)) = self.since[place].zip(tick) else {
            return 0.;
        };
        let passed = tick.saturating_sub(since) as f32 + if extra { 1.5 } else { 1. };
        let part = (passed / Self::STEPS[place]).min(1.);
        1. - part * part * (3. - 2. * part)
    }
}
use mido::pacing::*;
use sdl3::{
    event::Event,
    gamepad::{Axis, Button, Gamepad},
    keyboard::{Keycode, Scancode as Key},
    pixels::{Color, FColor, PixelFormat},
    render::{FPoint, FRect, Texture, TextureCreator, Vertex, VertexIndices, WindowCanvas},
    video::WindowContext,
};
use std::time::{Duration, Instant};
use zakuro_core::services::hid::{InputState, PadState as Pad};
#[cfg(test)]
use zakuro_core::AUDIO_SAMPLE_RATE;
include!("pacing.rs");
pub struct Desktop {
    pub canvas: WindowCanvas,
    // Keep the Vulkan queue alive until the SDL renderer is gone.
    pub shared: Option<std::sync::Arc<zakuro_gpu::SharedDevice>>,
    pub live_textures: crate::packages::textures::Live,
    texture_drop: Option<std::path::PathBuf>,
    pub mod_selection: crate::packages::Selection,
    pub direct: u64,
    // Optional host timings. They include queue and swapchain waits, not
    // device timestamps. Extra cadence samples are counted on the same tick.
    pub stages: Option<[u128; 4]>,
    pub capture: Option<std::path::PathBuf>,
    pub host_copy: u64,
    events: sdl3::EventPump,
    pad: Option<Gamepad>,
    keyboard_active: bool,
    naming: bool,
    pub typed: String,
    pads: Option<sdl3::GamepadSubsystem>,
    audio: Option<::mido::pacing::Output>,
    pub(crate) playback: Playback,
    deadline: Instant,
    fifo: bool,
    cadence: Cadence,
    rate: u8,
    boost: Boost,
    fast_phase: u8,
    ramp_play: bool,
    unpaced: bool,
    work_time: Duration,
    present_time: Duration,
    pub open_settings: bool,
    prefs: crate::settings::Settings,
    focus: mido::input::Focus,
    await_release: bool,
    pub peek: bool,
    pub inspect: bool,
    pub pointer: Option<(f32, f32)>,
    pub clicked: bool,
    pub look: f32,
    mouse_look: mido::camera::Capture,
    pub motion: mido::camera::Motion,
    pub mapper: bool,
    pub scale_tap: bool,
    pub state_request: Option<bool>,
    pub fiends: bool,
    scale_button: bool,
    pub mouse_held: bool,
    pub presented: u64,
    pub late: u64,
    effects: crate::display::Effects,
    _sdl: sdl3::Sdl,
}
pub type Layer<'a> = Option<Texture<'a>>;
/// A picture over the scene, and which of them the texture holds.
#[derive(Default)]
pub struct Overlay<'a> {
    texture: Layer<'a>,
    revision: u64,
}

// Battle faces at the window's resolution, and what they were drawn for.
#[derive(Default)]
pub struct Faces<'a> {
    texture: Layer<'a>,
    drawn: Option<(u64, [u32; 3])>,
    rect: [i32; 4],
}
impl Desktop {
    pub fn free_camera(&self) -> bool {
        self.prefs.camera.free_camera
    }
    pub fn new(o: &Options, renderer: presenter::Renderer) -> Result<Self> {
        let sdl = sdl3::init()?;
        let video = sdl.video()?;
        ::mido::support::backend("video", video.current_video_driver());
        let window = |vulkan: bool| -> Result<_> {
            let mut builder = video.window(
                if o.practice.is_some() {
                    "Masakado | Fiend practice | Saves discarded on exit"
                } else {
                    "Masakado"
                },
                1280,
                (1280. / o.aspect).round() as u32,
            );
            builder.resizable().position_centered().high_pixel_density();
            if vulkan {
                builder.vulkan();
            }
            let initial = o.fullscreen && video.current_video_driver() == "wayland";
            if initial {
                builder.fullscreen();
            }
            let mut win = builder.build()?;
            // The standalone executable has no asset directory. An unavailable
            // window icon should never prevent the game from starting.
            if let Ok(icon) =
                sdl3::iostream::IOStream::from_bytes(include_bytes!("../scripts/masakado.png"))
                    .and_then(|mut stream| sdl3::surface::Surface::load_png_io(&mut stream))
            {
                win.set_icon(icon);
            }
            if o.fullscreen && !initial {
                win.set_fullscreen(true)?
            }
            Ok(win)
        };
        let (canvas, shared) = renderer.canvas(
            video.current_video_driver(),
            !o.console && crate::developer_env("READBACK").is_none(),
            window,
        )?;
        let events = sdl.event_pump()?;
        let pads = sdl.gamepad().ok();
        let mut playback = Playback::default();
        let audio = playback
            .open_audio(&sdl)
            .map_err(|e| log::warn!("Audio unavailable: {e}"))
            .ok();
        if let Some(stream) = &audio {
            stream.set_gain(o.prefs.gain())?;
        }
        let mut host = Self {
            open_settings: false,
            prefs: crate::settings::Settings {
                interpolation: renderer != presenter::Renderer::Software && o.interpolate,
                ..o.prefs
            },
            focus: Default::default(),
            await_release: false,
            canvas,
            shared,
            mod_selection: Default::default(),
            live_textures: Default::default(),
            texture_drop: None,
            direct: 0,
            stages: crate::developer_env("TIMING").map(|_| [0; 4]),
            capture: None,
            host_copy: 0,
            events,
            pad: None,
            keyboard_active: false,
            naming: false,
            typed: String::new(),
            pads,
            audio,
            playback,
            deadline: Instant::now(),
            fifo: false,
            cadence: Cadence::default(),
            rate: 10,
            boost: Default::default(),
            fast_phase: 0,
            ramp_play: !o.console && o.replay.is_none() && mido::pacing::prefer_ramp(),
            unpaced: false,
            work_time: Duration::ZERO,
            present_time: Duration::ZERO,
            peek: false,
            inspect: false,
            pointer: None,
            clicked: false,
            look: 0.,
            mouse_look: Default::default(),
            motion: Default::default(),
            mapper: false,
            scale_tap: false,
            state_request: None,
            fiends: false,
            scale_button: false,
            mouse_held: false,
            presented: 0,
            late: 0,
            effects: o.prefs.effects,
            _sdl: sdl,
        };
        host.connect();
        host.configure_pacing(o.frames != u64::MAX && crate::developer_env("UNPACED").is_some());
        Ok(host)
    }
    pub fn gamepad(&self) -> Option<Legends> {
        self.pad
            .as_ref()
            .filter(|_| !self.keyboard_active)
            .map(Legends::read)
    }
    fn connect(&mut self) {
        mido::input::reconnect(self.pads.as_ref(), &mut self.pad);
    }
    pub fn after_restore(&mut self) -> Result<()> {
        self.await_release = true;
        self.boost = Default::default();
        self.fast_forward(10)?;
        self.playback.suspend();
        if let Some(stream) = &self.audio {
            stream.pause()?;
            stream.clear()?;
        }
        self.deadline = std::time::Instant::now();
        Ok(())
    }
    pub fn naming(&mut self, editing: bool) {
        if self.naming == editing {
            return;
        }
        self.typed.clear();
        self.naming = editing;
        let window = self.canvas.window();
        let text = window.subsystem().text_input();
        if editing {
            text.start(window);
        } else {
            text.stop(window);
            // A held Return must not also accept the following prompt.
            self.await_release |= self
                .events
                .keyboard_state()
                .is_scancode_pressed(Key::Return);
        }
    }

    pub fn poll(
        &mut self,
        aspect: f32,
        field: bool,
        attack: bool,
        minimap: bool,
    ) -> Result<Option<InputState>> {
        self.scale_tap = false;
        self.state_request = None;
        self.typed.clear();
        let mut reconnect = false;
        self.clicked = false;
        self.look = 0.;
        let interact = field
            && self.prefs.camera.free_camera
            && self.prefs.bindings.field_interact()
            && !self.await_release;
        for event in self.events.poll_iter() {
            if !matches!(event, Event::DropFile { .. })
                && !self.focus.accepts(self.canvas.window(), &event)
            {
                continue;
            }
            if matches!(
                event,
                Event::Window {
                    win_event: sdl3::event::WindowEvent::FocusLost,
                    ..
                }
            ) {
                self.typed.clear();
                self.clicked = false;
                self.await_release = true;
            }
            self.keyboard_active = keyboard_active(&event, self.keyboard_active);
            if self.mouse_look.event(&event, interact) {
                continue;
            }
            match event {
                Event::Quit { .. }
                | Event::KeyDown {
                    keycode: Some(Keycode::F10),
                    ..
                } => return Ok(None),
                Event::DropFile { filename, .. } => {
                    self.texture_drop = Some(filename.into());
                    self.open_settings = true;
                }
                Event::GamepadAdded { .. } | Event::GamepadRemoved { .. } => reconnect = true,
                Event::TextInput { text, .. } if self.naming && !self.await_release => {
                    self.typed
                        .extend(text.chars().filter(|c| !c.is_control()).take(8));
                }
                Event::KeyDown {
                    scancode: Some(key @ (Key::Return | Key::Backspace)),
                    repeat: false,
                    ..
                } if self.naming && !self.await_release => {
                    self.typed
                        .push(if key == Key::Return { '\n' } else { '\u{8}' });
                }
                Event::KeyDown {
                    scancode: Some(k),
                    repeat: false,
                    ..
                } if minimap && self.prefs.bindings.minimap_key(k) => self.scale_tap = true,
                Event::KeyDown {
                    scancode: Some(k),
                    repeat: false,
                    ..
                } if field && self.prefs.bindings.state_key(k).is_some() => {
                    self.state_request = self.prefs.bindings.state_key(k);
                }
                Event::GamepadButtonDown { which, button, .. }
                    if field
                        && !self.await_release
                        && self.pad.as_ref().is_some_and(|p| {
                            p.id().ok() == Some(which) && p.axis(Axis::TriggerLeft) > 16384
                        })
                        && self.prefs.bindings.state_button(button).is_some() =>
                {
                    self.state_request = self.prefs.bindings.state_button(button);
                }
                Event::GamepadButtonDown { which, button, .. }
                    if minimap
                        && !self.await_release
                        && self.pad.as_ref().and_then(|p| p.id().ok()) == Some(which)
                        && self
                            .prefs
                            .bindings
                            .poll(|_| false, |b| b == button)
                            .0
                            .contains(Pad::SELECT) =>
                {
                    self.scale_tap = true;
                    self.scale_button = true;
                }
                Event::KeyDown {
                    keycode: Some(Keycode::F11),
                    repeat: false,
                    ..
                } => {
                    let w = self.canvas.window_mut();
                    w.set_fullscreen(w.fullscreen_state() == sdl3::video::FullscreenType::Off)?;
                }
                Event::KeyDown {
                    scancode: Some(Key::F6),
                    repeat: false,
                    ..
                }
                | Event::GamepadButtonDown {
                    button: Button::LeftStick,
                    ..
                } => self.open_settings = true,
                Event::MouseMotion {
                    mousestate, xrel, ..
                } if mousestate.right() => {
                    self.look += xrel;
                }
                Event::MouseButtonDown {
                    mouse_btn: sdl3::mouse::MouseButton::Left,
                    ..
                } => self.clicked = true,
                _ => (),
            }
        }
        if reconnect {
            self.connect()
        }
        let ready = self.focus.ready(self.canvas.window());
        self.await_release |= !ready;
        let keys = self.events.keyboard_state();
        let held = |key| keys.is_scancode_pressed(key);
        let mut input = InputState::default();
        let bindings = if self.naming {
            self.prefs.bindings.naming()
        } else {
            self.prefs.bindings
        };
        let (mut buttons, mapper, mut x, mut y) = bindings.poll(
            |k| {
                if self.naming {
                    matches!(
                        k,
                        Key::Up | Key::Down | Key::Left | Key::Right | Key::KpEnter | Key::F2
                    ) && held(k)
                } else {
                    held(k) && !(k == Key::E && self.mouse_look.owns_e())
                }
            },
            |b| self.pad.as_ref().is_some_and(|p| p.button(b)),
        );
        if self.naming && held(Key::Escape) {
            buttons.insert(Pad::B);
        }
        // A held minimap zoom press belongs to the HUD until release, even across a menu.
        if self.scale_button {
            self.scale_button = buttons.contains(Pad::SELECT);
            buttons.remove(Pad::SELECT);
        }
        input.buttons = buttons;
        self.mapper = mapper;
        let axis = |a| self.pad.as_ref().map_or(0., |p| p.axis(a) as f32 / 32768.);
        if x == 0. && y == 0. {
            x = axis(Axis::LeftX);
            y = -axis(Axis::LeftY);
        }
        let len = x.hypot(y);
        if len > 0.18 {
            input.circle_x = x / len.max(1.);
            input.circle_y = y / len.max(1.);
        }
        input.c_stick_x = axis(Axis::RightX);
        input.c_stick_y = -axis(Axis::RightY);
        let trigger = axis(Axis::TriggerRight);
        let enabled =
            ready && !self.await_release && !self.open_settings && !self.naming && !reconnect;
        self.boost.sample(
            held(self.prefs.bindings.boost_key()),
            if self.prefs.speed_trigger {
                trigger
            } else {
                0.
            },
            enabled,
            self.prefs.speed_toggle,
        );
        self.inspect = held(Key::F1) || (!self.prefs.speed_trigger && trigger > 0.5);
        let alt = held(Key::LAlt) || held(Key::RAlt);
        self.peek = (held(Key::Tab) && !alt) || axis(Axis::TriggerLeft) > 0.5;
        let mouse = self.events.mouse_state();
        self.mouse_held = mouse.left();
        let rect = viewport(self.canvas.window().size(), aspect);
        let (x, y) = ((mouse.x() - rect.x) / rect.w, (mouse.y() - rect.y) / rect.h);
        // Each relative event already reports the button state at motion time.
        // Releasing before the next display tick must not discard the drag.
        self.look = if self.canvas.window().has_input_focus() {
            self.look * 1280. / rect.w
        } else {
            0.
        };
        self.pointer = ((0.0..1.).contains(&x) && (0.0..1.).contains(&y)).then_some((x, y));
        if self.peek && (mouse.left() || self.clicked) {
            let area = viewport(self.canvas.window().size(), 4. / 3.);
            let x = (mouse.x() - area.x) / area.w;
            let y = (mouse.y() - area.y) / area.h;
            if (0.0..1.).contains(&x) && (0.0..1.).contains(&y) {
                input.touch = Some(((x * 320.) as u16, (y * 240.) as u16))
            }
        }
        let available = field
            && !self.await_release
            && !self.open_settings
            && !self.peek
            && !self.inspect
            && !mapper
            && !buttons.contains(Pad::Y)
            && !alt
            && input.c_stick_x.hypot(input.c_stick_y) <= 0.18
            && (self.pad.is_none() || self.keyboard_active);
        let (motion, pressed) = self.mouse_look.finish(
            self.canvas.window(),
            &self._sdl.mouse(),
            self.prefs.camera,
            available,
            attack,
        );
        self.motion = motion;
        input.buttons |= pressed;
        if motion.captured {
            self.pointer = None;
            self.clicked = false;
            self.mouse_held = false;
        }
        if self.fifo
            && !self.await_release
            && (!input.buttons.is_empty()
                || input.touch.is_some()
                || input.circle_x.abs().max(input.circle_y.abs()) > 0.4)
        {
            self.playback.navigating = 4;
        }
        if self.await_release {
            self.await_release = !ready
                || !input.buttons.is_empty()
                || self.mouse_held
                || self.mapper
                || self.inspect
                || self.peek
                || input.circle_x != 0.
                || input.circle_y != 0.;
            self.look = 0.;
            self.mouse_held = false;
            self.clicked = false;
            self.mapper = false;
            self.scale_tap = false;
            self.inspect = false;
            self.peek = false;
            self.state_request = None;
            return Ok(Some(InputState::default()));
        }
        if self.state_request.is_some() && !reconnect && !self.open_settings {
            self.peek = false;
            self.mapper = false;
            self.scale_tap = false;
            self.await_release = true;
            self.clicked = false;
            return Ok(Some(InputState::default()));
        }
        self.state_request = None;
        Ok(Some(input))
    }
    // Only explicit diagnostic frames can block on reading back SDL.
    // Sample the final renderer target before presentation, including HUD.
    fn read_capture(&mut self) -> Result<()> {
        let Some(path) = self.capture.take() else {
            return Ok(());
        };
        let began = Instant::now();
        let image = self
            .canvas
            .read_pixels(None)?
            .convert_format(PixelFormat::RGBA32)?;
        let (w, h) = (image.width(), image.height());
        let pitch = image.pitch() as usize;
        let rgba = image.with_lock(|b| {
            b.chunks_exact(pitch)
                .flat_map(|row| row[..w as usize * 4].iter().copied())
                .collect()
        });
        crate::save(&path, &(std::sync::Arc::new(rgba), w, h))?;
        // Readback and encoding must not raise the adaptive render budget.
        if let Some(started) = &mut self.playback.started {
            *started += began.elapsed();
        }
        Ok(())
    }
    pub fn compose<'a>(
        &mut self,
        s: &mut zakuro_core::System,
        creator: &'a TextureCreator<WindowContext>,
        pictures: &mut Pictures<'a>,
        ui: Option<&crate::ui::Ui>,
        aspect: f32,
        // The tick, while the scene comes back from behind Camp.
        melt: Option<u64>,
        extra: bool,
    ) -> Result<bool> {
        if self.shared.is_none() {
            return Ok(false);
        }
        if !extra {
            if let Some(place) = pictures.melt.sample(s.gpu.backdrop(), melt) {
                std::mem::swap(&mut pictures.composed, &mut pictures.melting[place]);
            }
        }
        if ui.is_some_and(|ui| ui.kept) {
            if pictures.keeping.is_none() && pictures.composed.is_some() {
                std::mem::swap(&mut pictures.composed, &mut pictures.kept);
                pictures.keeping = Some(std::mem::take(&mut pictures.regions));
            }
        } else if !ui.is_some_and(crate::ui::Ui::leaving) {
            pictures.keeping = None;
        }
        let dst = viewport(self.canvas.output_size()?, aspect);
        let regions = ui.map(crate::ui::Ui::regions).unwrap_or_default();
        // They are laid out as the page is, and would not fit another one.
        if regions != pictures.regions {
            pictures.melt.since[2] = None;
        }
        // Keep a rearranged sheet in guest pixels until SDL places its
        // individual regions. Otherwise compose straight to the drawable.
        let (w, h) = if regions.is_empty() {
            presenter::pixel_size(dst)
        } else {
            let scale = s.gpu.scale();
            (400 * scale, 240 * scale)
        };
        // Only a 1:1 HUD can share the scene pass. Scale the premultiplied
        // overlay separately at other sizes, retaining its logical hit areas.
        let separate = !regions.is_empty()
            || (w, h) != crate::ui::extent(aspect)
            || ui.is_some_and(|ui| ui.has_crt() || ui.moving() || ui.over_scene())
            || melt.is_some();
        let begin = self.stages.map(|_| Instant::now());
        let pixels = {
            let ui = if separate { None } else { ui };
            let target = presenter::target(
                &mut self.canvas,
                &self.shared,
                creator,
                &mut pictures.composed,
                (w, h),
            )?;
            let [cw, ch] = ui.map_or([0, 0], |v| [v.layer().width(), v.layer().height()]);
            let params = zakuro_gpu::DisplayParams {
                target,
                size: [w, h],
                canvas: [cw, ch],
                pixels: ui.map_or(&[][..], |u| u.layer().data()),
                revision: ui.map_or(0, |u| u.revision),
                offset: [
                    (w - cw) as f32 * 0.5,
                    (h - ch) as f32 * 0.5 + ui.map_or(0, |u| u.battle_inset()) as f32,
                ],
                gap: 0.,
                column_gap: [0.; 2],
                opacity: 1.,
                style: self.effects.style,
                mask: self.effects.mask,
                gain: self.effects.gain as f32 / 10.,
                sharpness: self.effects.sharpness as f32 / 100.,
                damage: ui.and_then(|v| v.damage.as_ref().map(|a| a.as_slice())),
            };
            s.display_top(&params)?
        };
        let copied = begin.map(|_| Instant::now());
        let Some(rgba) = pixels else { return Ok(false) };
        let frame = pictures.composed.as_mut().ok_or("Missing Vulkan texture")?;
        if rgba.is_empty() {
            self.direct += 1
        } else {
            frame.finish();
            frame.texture.update(None, rgba, w as usize * 4)?;
            self.host_copy += 1
        }
        self.canvas.set_draw_color(Color::RGB(0, 0, 0));
        self.canvas.clear();
        frame.texture.set_alpha_mod(255);
        if let (Some(kept), Some(regions)) = (&mut pictures.kept, &pictures.keeping) {
            kept.texture.set_alpha_mod(255);
            self.draw_scene(&kept.texture, dst, regions)?;
        } else {
            self.draw_scene(&frame.texture, dst, &regions)?;
        }
        for (place, before) in pictures.melting.iter_mut().enumerate() {
            let left = pictures.melt.left(place, melt, extra);
            let shown = left > 0. && pictures.keeping.is_none();
            let Some(before) = before.as_mut().filter(|_| shown) else {
                continue;
            };
            before
                .texture
                .set_blend_mode(sdl3::render::BlendMode::Blend);
            before.texture.set_alpha_mod((left * 255.).round() as u8);
            self.draw_scene(&before.texture, dst, &regions)?;
        }
        pictures.regions = regions;
        if let Some(ui) = ui.filter(|_| separate) {
            self.draw_crt(ui, dst)?;
            for sheet in ui.sheets() {
                let overlay = match sheet.kind {
                    Kind::Page => &mut pictures.details,
                    Kind::Held => &mut pictures.held,
                    Kind::Cover => &mut pictures.cover,
                };
                self.draw_sheet(creator, overlay, &sheet, dst)?;
            }
        }
        if let Some(ui) = ui {
            self.draw_glass(creator, &mut pictures.glass, ui, dst)?;
        }
        if let (Some(t), Some(begin), Some(copied)) = (&mut self.stages, begin, copied) {
            t[0] += copied.duration_since(begin).as_micros();
            t[1] += copied.elapsed().as_micros();
            t[2] += u128::from(extra);
            t[3] = ui.map_or(0, |u| u.revision.into());
        }
        if let Some(ui) = ui {
            self.draw_faces(creator, &mut pictures.sharp, ui, dst)?;
        }
        if extra {
            self.deadline += self.cadence.consume();
        }
        self.read_capture()?;
        self.present();
        Ok(true)
    }
    pub fn draw<'a>(
        &mut self,
        creator: &'a TextureCreator<WindowContext>,
        layer: &mut Layer<'a>,
        overlay: &mut Overlay<'a>,
        faces: &mut Faces<'a>,
        [held, cover]: [&mut Overlay<'a>; 2],
        glass: &mut Glass<'a>,
        ui: Option<&crate::ui::Ui>,
        pixels: &[u8],
        w: u32,
        h: u32,
        aspect: f32,
    ) -> Result<()> {
        if layer.as_ref().is_none_or(|t| {
            let q = t.query();
            (q.width, q.height) != (w, h)
        }) {
            *layer = Some(creator.create_texture_streaming(PixelFormat::RGBA32, w, h)?);
        }
        let t = layer.as_mut().unwrap();
        t.update(None, pixels, w as usize * 4)?;
        let dst = viewport(self.canvas.output_size()?, aspect);
        self.canvas.set_draw_color(Color::RGB(0, 0, 0));
        self.canvas.clear();
        self.draw_scene(t, dst, &ui.map(crate::ui::Ui::regions).unwrap_or_default())?;
        if let Some(ui) = ui {
            self.draw_crt(ui, dst)?;
            for sheet in ui.sheets() {
                let overlay = match sheet.kind {
                    Kind::Page => &mut *overlay,
                    Kind::Held => &mut *held,
                    Kind::Cover => &mut *cover,
                };
                self.draw_sheet(creator, overlay, &sheet, dst)?;
            }
            self.draw_glass(creator, glass, ui, dst)?;
            self.draw_faces(creator, faces, ui, dst)?;
        }
        self.read_capture()?;
        self.present();
        Ok(())
    }
    /// Window pixels to a step of the 1280x720 grid of host controls.
    pub fn density(&self, aspect: f32) -> f32 {
        self.canvas.output_size().map_or(1., |size| {
            let dst = viewport(size, aspect);
            (dst.w / 1280.).min(dst.h / 720.)
        })
    }
    fn draw_scene(
        &mut self,
        tex: &Texture<'_>,
        dst: FRect,
        regions: &[crate::ui::Region],
    ) -> Result<()> {
        if regions.is_empty() {
            self.canvas.copy(tex, None, dst)?;
            return Ok(());
        }
        let size = tex.query();
        let k = (dst.w / 1280.).min(dst.h / 720.);
        for region in regions {
            let [sx, sy, sw, sh] = region.source.map(|i| i as f32);
            let [x, y, w, h] = region.dest.map(|i| i as f32);
            let (u, v) = (size.width as f32 / 400., size.height as f32 / 240.);
            let src = FRect::new(sx * u, sy * v, sw * u, sh * v);
            let rect = FRect::new(
                dst.x + dst.w * 0.5 + (x - 640.) * k,
                dst.y + dst.h * 0.5 + (y - 360.) * k,
                w * k,
                h * k,
            );
            self.canvas.copy(tex, src, rect)?;
        }
        Ok(())
    }
    // Over the HUD, placed as draw_sheet places a 1280x720 canvas.
    fn draw_faces<'a>(
        &mut self,
        creator: &'a TextureCreator<WindowContext>,
        faces: &mut Faces<'a>,
        ui: &crate::ui::Ui,
        dst: FRect,
    ) -> Result<()> {
        let k = (dst.w / 1280.).min(dst.h / 720.);
        let origin = [
            dst.x + dst.w / 2. - 640. * k,
            dst.y + dst.h / 2. - (360. - ui.battle_inset() as f32) * k,
        ];
        let key = (ui.revision, [origin[0], origin[1], k].map(f32::to_bits));
        if faces.drawn != Some(key) {
            faces.drawn = Some(key);
            faces.rect = [0; 4];
            if let Some((rect, pixels)) = ui.sharp_faces(origin, k) {
                let [_, _, w, h] = rect.map(|v| v as u32);
                if w > 0 && h > 0 {
                    if faces.texture.as_ref().is_none_or(|t| {
                        let q = t.query();
                        (q.width, q.height) != (w, h)
                    }) {
                        let mut tex =
                            creator.create_texture_streaming(PixelFormat::RGBA32, w, h)?;
                        tex.set_blend_mode(sdl3::render::BlendMode::Blend);
                        faces.texture = Some(tex);
                    }
                    let tex = faces.texture.as_mut().unwrap();
                    tex.update(None, &pixels, w as usize * 4)?;
                    faces.rect = rect;
                }
            }
        }
        let [x, y, w, h] = faces.rect.map(|v| v as f32);
        if let Some(tex) = faces.texture.as_ref().filter(|_| w > 0. && h > 0.) {
            self.canvas.copy(tex, None, FRect::new(x, y, w, h))?;
        }
        Ok(())
    }
    // The moving lines and dots, under the HUD: its see-through cards, their
    // art and their lettering all cover them. Drawn straight to the window, so
    // they move without a repaint.
    fn draw_crt(&mut self, ui: &crate::ui::Ui, dst: FRect) -> Result<()> {
        let k = (dst.w / 1280.).min(dst.h / 720.);
        let origin = [
            dst.x + dst.w / 2. - 640. * k,
            dst.y + dst.h / 2. - (360. - ui.battle_inset() as f32) * k,
        ];
        let rects = ui.crt_rects();
        if rects.is_empty() {
            return Ok(());
        }
        self.canvas.set_blend_mode(sdl3::render::BlendMode::Blend);
        for ([x, y, w, h], alpha) in rects {
            self.canvas
                .set_draw_color(sdl3::pixels::Color::RGBA(255, 255, 255, alpha));
            self.canvas.fill_rect(FRect::new(
                origin[0] + x * k,
                origin[1] + y * k,
                w * k,
                h * k,
            ))?;
        }
        self.canvas.set_blend_mode(sdl3::render::BlendMode::None);
        Ok(())
    }
    // The same on the pages of Camp, where the backdrop shows through. They
    // light up what is there, so a page needs no repaint for them.
    fn draw_glass<'a>(
        &mut self,
        creator: &'a TextureCreator<WindowContext>,
        glass: &mut Glass<'a>,
        ui: &crate::ui::Ui,
        dst: FRect,
    ) -> Result<()> {
        use sdl3::render::BlendMode;
        // The backdrop is about this much short of white.
        const LIGHT: u8 = 150;
        let Some(open) = ui.openings() else {
            glass.revision = 0;
            return Ok(());
        };
        let [w, h] = open.size;
        let fits = |tex: &Option<Texture<'_>>, (w, h): (u32, u32)| {
            tex.as_ref().is_some_and(|tex| {
                let q = tex.query();
                (q.width, q.height) == (w, h)
            })
        };
        if !fits(&glass.mask, (w, h)) {
            let mut mask = creator.create_texture_streaming(PixelFormat::RGBA32, w, h)?;
            mask.set_blend_mode(BlendMode::Mul);
            glass.mask = Some(mask);
            glass.revision = 0;
        }
        let k = (dst.w / 1280.).min(dst.h / 720.);
        let rect = FRect::new(
            dst.x + (dst.w - w as f32 * k) / 2.,
            dst.y + (dst.h - h as f32 * k) / 2.,
            w as f32 * k,
            h as f32 * k,
        );
        let size = (rect.w.round().max(1.) as u32, rect.h.round().max(1.) as u32);
        if !fits(&glass.stage, size) {
            let mut stage = creator.create_texture_target(PixelFormat::RGBA32, size.0, size.1)?;
            stage.set_blend_mode(BlendMode::Add);
            stage.set_color_mod(LIGHT, LIGHT, LIGHT);
            glass.stage = Some(stage);
        }
        let (Some(mask), Some(stage)) = (&mut glass.mask, &mut glass.stage) else {
            return Ok(());
        };
        // While the page before goes, the way it was open holds.
        if glass.revision != open.revision && !(ui.leaving() && glass.revision != 0) {
            mask.update(None, &open.pixels, w as usize * 4)?;
            glass.revision = open.revision;
        }
        let veil = ui.covered();
        let effects = ui.page_effects();
        self.canvas.with_texture_canvas(stage, |canvas| {
            canvas.set_draw_color(Color::RGB(0, 0, 0));
            canvas.clear();
            canvas.set_blend_mode(BlendMode::Blend);
            for ([x, y, w, h], alpha) in effects {
                canvas.set_draw_color(Color::RGBA(255, 255, 255, alpha));
                let _ = canvas.fill_rect(FRect::new(x * k, y * k, w * k, h * k));
            }
            canvas.set_blend_mode(BlendMode::None);
            // The backdrop alone lets all of them through.
            let ([top, end], cover) = veil.unwrap_or(([0.; 2], 0.));
            for (from, to, cover) in [(0., top, 0.), (top, end, cover), (end, 1., 0.)] {
                if to <= from {
                    continue;
                }
                let strength = ((1. - cover) * 255.).round() as u8;
                mask.set_alpha_mod(strength);
                mask.set_color_mod(strength, strength, strength);
                let part = |w: f32, h: f32| FRect::new(0., from * h, w, (to - from) * h);
                let _ = canvas.copy(mask, part(w as f32, h as f32), part(rect.w, rect.h));
            }
        })?;
        let Some(squares) = ui.page_squares() else {
            self.canvas.copy(stage, None, rect)?;
            return Ok(());
        };
        for [l, t, r, b] in squares.areas() {
            let part = |x: f32, y: f32, w: f32, h: f32| {
                FRect::new(x + l * w, y + t * h, (r - l) * w, (b - t) * h)
            };
            let from = part(0., 0., size.0 as f32, size.1 as f32);
            self.canvas
                .copy(stage, from, part(rect.x, rect.y, rect.w, rect.h))?;
        }
        Ok(())
    }
    fn draw_sheet<'a>(
        &mut self,
        creator: &'a TextureCreator<WindowContext>,
        overlay: &mut Overlay<'a>,
        sheet: &crate::ui::Sheet<'_>,
        dst: FRect,
    ) -> Result<()> {
        let layer = sheet.pixels;
        let (overlay, revision) = (&mut overlay.texture, &mut overlay.revision);
        let (cw, ch) = (layer.width(), layer.height());
        if overlay.as_ref().is_none_or(|tex| {
            let q = tex.query();
            (q.width, q.height) != (cw, ch)
        }) {
            *revision = 0;
            let tex = creator.create_texture_streaming(PixelFormat::RGBA32, cw, ch)?;
            // tiny-skia stores premultiplied color. The SDL renderer and
            // texture are live on this thread for the entire call.
            if !unsafe {
                sdl3::sys::render::SDL_SetTextureBlendMode(
                    tex.raw(),
                    sdl3::sys::blendmode::SDL_BLENDMODE_BLEND_PREMULTIPLIED,
                )
            } {
                return Err(sdl3::get_error().into());
            }
            *overlay = Some(tex);
        }
        let tex = overlay.as_mut().unwrap();
        if *revision != sheet.revision {
            if let Some([x, y, r, b]) = sheet
                .damage
                .filter(|_| revision.wrapping_add(1) == sheet.revision)
            {
                let start = (y * cw + x) as usize * 4;
                tex.update(
                    sdl3::rect::Rect::new(x as i32, y as i32, r - x, b - y),
                    &layer.data()[start..],
                    cw as usize * 4,
                )?;
            } else {
                tex.update(None, layer.data(), cw as usize * 4)?;
            }
            *revision = sheet.revision;
        }
        // Its colors are premultiplied, so they fade along.
        let strength = (sheet.opacity * 255.).round() as u8;
        tex.set_alpha_mod(strength);
        tex.set_color_mod(strength, strength, strength);
        let k = (dst.w / 1280.).min(dst.h / 720.);
        let zoom = sheet.zoom;
        let rect = if zoom != 1. && zoom == k {
            // Already in window pixels. Keep it on them.
            FRect::new(
                (dst.x + (dst.w - cw as f32) * 0.5).round(),
                (dst.y + (dst.h - ch as f32) * 0.5).round(),
                cw as f32,
                ch as f32,
            )
        } else {
            let k = k / zoom;
            FRect::new(
                dst.x + dst.w / 2. - cw as f32 * 0.5 * k,
                dst.y + dst.h / 2. - (ch as f32 * 0.5 - sheet.inset as f32 * zoom) * k,
                cw as f32 * k,
                ch as f32 * k,
            )
        };
        let Some(squares) = sheet.squares else {
            let [l, t, r, b] = sheet.area;
            let part = |w: f32, h: f32| [l * w, t * h, (r - l) * w, (b - t) * h];
            let [x, y, w, h] = part(cw as f32, ch as f32);
            let [left, top, width, height] = part(rect.w, rect.h);
            let place = FRect::new(rect.x + left, rect.y + top, width, height);
            self.canvas.copy(tex, FRect::new(x, y, w, h), place)?;
            return Ok(());
        };
        let corners: Vec<_> = squares
            .areas()
            .flat_map(|[l, t, r, b]| [[l, t], [r, t], [r, b], [l, t], [r, b], [l, b]])
            .map(|[x, y]| Vertex {
                position: FPoint::new(rect.x + x * rect.w, rect.y + y * rect.h),
                color: FColor::RGBA(1., 1., 1., 1.),
                tex_coord: FPoint::new(x, y),
            })
            .collect();
        if !corners.is_empty() {
            self.canvas
                .render_geometry(&corners, Some(tex), VertexIndices::Sequential)?;
        }
        Ok(())
    }
}
// Switching devices is presentation-only. A small stick drift or synthetic
// cursor motion from the compositor must not change every key in the HUD.
fn keyboard_active(event: &Event, previous: bool) -> bool {
    match event {
        Event::KeyDown { repeat: false, .. } | Event::MouseButtonDown { .. } => true,
        Event::MouseMotion {
            which, xrel, yrel, ..
        } if *which != u32::MAX && xrel.abs() + yrel.abs() > 0. => true,
        Event::GamepadButtonDown { .. } => false,
        Event::GamepadAxisMotion { value, .. } if value.unsigned_abs() >= 8192 => false,
        _ => previous,
    }
}

// Dagda's positional bindings and physical button legends are independent.
// Always look up the position used by poll(), including on a hotplug.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Legends([&'static str; 4]);
impl Default for Legends {
    fn default() -> Self {
        Self(["A", "B", "X", "Y"])
    }
}
impl Legends {
    fn read(p: &Gamepad) -> Self {
        use sdl3::gamepad::ButtonLabel as Label;
        let mut l = Self::default();
        for (i, b) in [Button::South, Button::East, Button::West, Button::North]
            .into_iter()
            .enumerate()
        {
            l.0[i] = match p.button_label_for_gamepad_type(b) {
                Label::A => "A",
                Label::B => "B",
                Label::X => "X",
                Label::Y => "Y",
                Label::Cross => "×",
                Label::Circle => "O",
                Label::Square => "Sq",
                Label::Triangle => "Tri",
                _ => l.0[i],
            };
        }
        l
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn physical_labels_follow_the_polled_position() {
        let layout = bindings::Bindings::default();
        for (guest, button, keyboard, deck) in [
            (Pad::X, Button::North, "X", "Y"),
            (Pad::Y, Button::West, "Y", "X"),
            (Pad::A, Button::South, "Enter", "A"),
            (Pad::B, Button::East, "Esc", "B"),
        ] {
            assert_eq!(layout.poll(|_| false, |b| b == button).0, guest);
            assert_eq!(layout.legend(guest, None), keyboard);
            assert_eq!(layout.legend(guest, Some(Legends::default())), deck);
        }
        assert_eq!(
            layout.legend(Pad::X, Some(Legends(["B", "A", "Y", "X"]))),
            "X"
        );
    }
}

#[cfg(test)]
mod melt_tests {
    use super::Melt;
    use zakuro_gpu::Backdrop;

    #[test]
    fn someone_on_a_page_leaves_smoothly() {
        let with = |figure| Backdrop {
            frozen: true,
            tiles: 1,
            figure,
        };
        let mut m = Melt::default();
        assert_eq!(m.sample(with(true), Some(1)), None);
        assert_eq!(m.sample(with(false), Some(2)), Some(2));
        let mut last = 1.;
        for tick in 2..14 {
            // The next one comes in meanwhile.
            if tick > 2 {
                assert_eq!(m.sample(with(tick > 11), Some(tick)), None);
            }
            let left = m.left(2, Some(tick), false);
            assert!(left <= last && last - left < 0.14, "{tick}");
            last = left;
        }
        assert_eq!(last, 0.);
    }

    #[test]
    fn the_scene_behind_camp_comes_back_smoothly() {
        let with = |tiles| Backdrop {
            frozen: true,
            tiles,
            figure: false,
        };
        let live = Backdrop::default();
        let mut m = Melt::default();
        // Squares coming in, standing and going change nothing.
        for (tick, tiles) in [(0, 1), (1, 4), (2, 25), (3, 9), (4, 2)] {
            assert_eq!(m.sample(with(tiles), Some(tick)), None);
            assert_eq!(m.left(1, Some(tick), false), 0.);
        }
        assert_eq!(m.sample(with(1), Some(5)), None);
        assert_eq!(
            m.sample(with(1), Some(6)),
            Some(1),
            "the first without squares"
        );
        let mut last = 1.;
        for tick in 6..20 {
            // The scene is back before the light is, as in a dungeon.
            if tick > 6 {
                let kept = m.sample(if tick < 14 { with(0) } else { live }, Some(tick));
                assert_eq!(kept, (tick == 14).then_some(0));
            }
            for extra in [false, true] {
                let left = m.left(1, Some(tick), extra);
                assert!(left <= last && last - left < 0.12, "{tick}");
                last = left;
            }
        }
        assert_eq!(last, 0.);
        assert!(m.left(0, Some(14), false) > 0.9);
        assert!((0.3..0.7).contains(&m.left(0, Some(20), false)));
        assert_eq!(m.left(0, Some(27), false), 0.);
        // Away from Camp nothing is kept.
        m.sample(with(0), None);
        assert_eq!(m.sample(live, None), None);
        assert_eq!(m.left(0, None, false), 0.);
    }
}
