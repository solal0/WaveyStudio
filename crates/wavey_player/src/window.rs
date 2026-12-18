//! The game in a window: winit for the window and input, the editor's own
//! renderer (`wavey_viewer::Headless`) for the frames, wgpu to put them on
//! screen. Each frame is read back from the renderer's GPU and written to
//! the window's surface; a direct-to-surface path is a later optimisation
//! (DECISIONS.md S-01).

use std::sync::Arc;
use std::time::{Duration, Instant};

use wavey_sim::replay::Action;
use wavey_sim::{Input, MouseBehavior, Peer, FRAME_HZ};
use wavey_viewer::Headless;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use crate::cli::{Args, Display};
use crate::game::{format_line, Game};
use crate::menu::{Choice, Menu};

/// At most this many simulation frames per drawn frame, so a slow frame
/// does not snowball (the editor's `MAX_FRAMES_PER_TICK`).
const MAX_STEPS: u32 = 4;

/// Runs `game` in a window until it is closed.
pub fn run(game: Game, args: &Args) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|err| format!("no window system: {err}"))?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        game,
        display: args.display,
        size: args.resolution,
        active: None,
        error: None,
        clock: Instant::now(),
        owed: Duration::ZERO,
        cursor: [0.0, 0.0],
        locked: false,
        menu: Menu::default(),
        held_keys: Vec::new(),
        held_buttons: Vec::new(),
    };
    event_loop
        .run_app(&mut app)
        .map_err(|err| format!("the window closed with an error: {err}"))?;
    app.game.shutdown();
    app.error.map_or(Ok(()), Err)
}

struct App {
    game: Game,
    display: Display,
    size: (u32, u32),
    active: Option<Active>,
    error: Option<String>,
    clock: Instant,
    owed: Duration,
    /// The cursor in frame pixels.
    cursor: [f32; 2],
    locked: bool,
    menu: Menu,
    /// Keys and mouse buttons the game saw go down and not yet up, let go
    /// when the menu opens so nothing stays held behind it.
    held_keys: Vec<String>,
    held_buttons: Vec<u8>,
}

struct Active {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    /// The surface is BGRA: the renderer's RGBA frames are swizzled.
    bgra: bool,
    viewer: Headless,
}

impl App {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<Active, String> {
        let mut attributes = Window::default_attributes()
            .with_title(self.game.name.clone())
            .with_inner_size(PhysicalSize::new(self.size.0, self.size.1))
            .with_min_inner_size(PhysicalSize::new(320, 240));
        if matches!(self.display, Display::Fullscreen | Display::Borderless) {
            attributes = attributes.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        // The game's icon, which the build writes as icon group 1.
        #[cfg(windows)]
        {
            use winit::platform::windows::{IconExtWindows as _, WindowAttributesExtWindows as _};
            if let Ok(icon) = winit::window::Icon::from_resource(1, None) {
                attributes = attributes
                    .with_window_icon(Some(icon.clone()))
                    .with_taskbar_icon(Some(icon));
            }
        }
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .map_err(|err| format!("cannot open a window: {err}"))?,
        );
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window.clone())
            .map_err(|err| format!("cannot draw into the window: {err}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|err| format!("no usable graphics card: {err}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("waveyplayer present"),
            ..Default::default()
        }))
        .map_err(|err| format!("cannot open the graphics card: {err}"))?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("the graphics card cannot draw into this window")?;
        let capabilities = surface.get_capabilities(&adapter);
        let format = [
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureFormat::Bgra8UnormSrgb,
        ]
        .into_iter()
        .find(|f| capabilities.formats.contains(f))
        .ok_or("the window offers no 8-bit sRGB format")?;
        if !capabilities.usages.contains(wgpu::TextureUsages::COPY_DST) {
            return Err("the window cannot be written to directly on this graphics card".into());
        }
        config.format = format;
        config.usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_DST;
        config.view_formats = Vec::new();
        surface.configure(&device, &config);

        let mut viewer = {
            let dom = self.game.client().ok_or("the local player never joined")?;
            Headless::from_dom(&dom, true)?
        };
        viewer.set_gui_scale(window.scale_factor() as f32);
        Ok(Active {
            window,
            surface,
            device,
            queue,
            config,
            bgra: format == wgpu::TextureFormat::Bgra8UnormSrgb,
            viewer,
        })
    }

    /// Pixels a point: GUI lays out in points, as on the real client.
    fn scale(&self) -> f32 {
        self.active
            .as_ref()
            .map_or(1.0, |active| active.window.scale_factor() as f32)
    }

    /// Tells the game the window's size in points and the viewer the scale
    /// its GUI draws at.
    fn viewport(&mut self) {
        let scale = self.scale();
        let Some(active) = self.active.as_mut() else {
            return;
        };
        active.viewer.set_gui_scale(scale);
        let size = [
            active.config.width as f32 / scale,
            active.config.height as f32 / scale,
        ];
        self.game
            .session
            .act(Peer::Client(0), Action::Viewport(size));
    }

    /// Opens or closes the escape menu. Opening lets go of whatever the
    /// game saw held, and tells it (`GuiService.MenuIsOpen`).
    fn set_menu(&mut self, open: bool) {
        if self.menu.open == open {
            return;
        }
        self.menu.open = open;
        self.menu.set_hover(None);
        if open {
            for code in std::mem::take(&mut self.held_keys) {
                self.game.input(Input::Key { code, down: false });
            }
            for button in std::mem::take(&mut self.held_buttons) {
                self.game.input(Input::Button {
                    button,
                    down: false,
                });
            }
        }
        self.game
            .session
            .act(Peer::Client(0), Action::MenuOpen(open));
    }

    fn choose(&mut self, choice: Choice, event_loop: &ActiveEventLoop) {
        match choice {
            Choice::Resume => self.set_menu(false),
            Choice::Reset => {
                self.game.session.act(Peer::Client(0), Action::Reset);
                self.set_menu(false);
            }
            Choice::Leave => event_loop.exit(),
        }
    }

    /// The size of the frame the menu draws in, and its scale.
    fn frame_size(&self) -> (u32, u32, f32) {
        let scale = self.scale();
        self.active.as_ref().map_or((1, 1, scale), |active| {
            (active.config.width, active.config.height, scale)
        })
    }

    /// Steps the simulation by the real time that passed, brings the view
    /// up to date and draws.
    fn frame(&mut self) -> Result<(), String> {
        let now = Instant::now();
        self.owed += now - self.clock;
        self.clock = now;
        let step = Duration::from_secs_f64(1.0 / FRAME_HZ);
        let mut steps = 0;
        while self.owed >= step && steps < MAX_STEPS {
            self.game.step();
            self.owed -= step;
            steps += 1;
        }
        if steps == MAX_STEPS {
            self.owed = Duration::ZERO;
        }
        for line in self.game.take_lines() {
            println!("{}", format_line(&line));
        }
        let Some(active) = self.active.as_mut() else {
            return Ok(());
        };
        let (changes, camera, behavior) = match self.game.session.sim_mut(Peer::Client(0)) {
            Some(client) => (
                client.take_view_changes(),
                client.camera(),
                client.mouse_behavior(),
            ),
            None => return Ok(()),
        };
        if !changes.is_empty() {
            if let Some(dom) = self.game.client() {
                active.viewer.apply_changes(&dom, &changes)?;
            }
        }
        if let Some((frame, fov)) = camera {
            let eye = [frame.position.x, frame.position.y, frame.position.z];
            let r = frame.rotation;
            let look_at = [eye[0] - r[2], eye[1] - r[5], eye[2] - r[8]];
            active.viewer.open_at(eye, look_at, fov);
        }
        let lock = behavior != MouseBehavior::Default && !self.menu.open;
        if lock != self.locked {
            self.locked = lock;
            let mode = if lock {
                CursorGrabMode::Locked
            } else {
                CursorGrabMode::None
            };
            let _ = active
                .window
                .set_cursor_grab(mode)
                .or_else(|_| active.window.set_cursor_grab(CursorGrabMode::Confined));
            active.window.set_cursor_visible(!lock);
        }
        active
            .viewer
            .tick(Duration::from_secs_f64(steps as f64 / FRAME_HZ));
        let (width, height) = (active.config.width, active.config.height);
        if let Some(rendered) = active.viewer.render_frame(width, height)? {
            let mut pixels = rendered.pixels;
            let scale = active.window.scale_factor() as f32;
            self.menu
                .draw(&mut pixels, width, height, scale, &self.game.name);
            active.present(pixels)?;
        }
        Ok(())
    }
}

impl Active {
    fn present(&mut self, mut pixels: Vec<u8>) -> Result<(), String> {
        let (width, height) = (self.config.width, self.config.height);
        if pixels.len() != (width * height * 4) as usize {
            // A frame drawn before the last resize.
            return Ok(());
        }
        if self.bgra {
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
        }
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(())
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err("the graphics card rejected the window's frame".into())
            }
        };
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &frame.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([]);
        self.queue.present(frame);
        Ok(())
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.active.is_some() {
            return;
        }
        match self.open(event_loop) {
            Ok(active) => {
                self.clock = Instant::now();
                self.active = Some(active);
                self.viewport();
            }
            Err(why) => {
                self.error = Some(why);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(active) = self.active.as_mut() {
                    active.resize(size.width, size.height);
                }
                self.viewport();
            }
            WindowEvent::ScaleFactorChanged { .. } => self.viewport(),
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                let down = event.state == ElementState::Pressed;
                // Escape belongs to the menu, never to the game; while the
                // menu is open, keys pick from it.
                if self.menu.open {
                    if down && !event.repeat {
                        if let Some(choice) = Choice::for_key(code) {
                            self.choose(choice, event_loop);
                        }
                    }
                    return;
                }
                if code == KeyCode::Escape && !self.game.hide_roblox_ui {
                    if down && !event.repeat {
                        self.set_menu(true);
                    }
                    return;
                }
                if event.repeat {
                    return;
                }
                if down {
                    if let Some(text) = event
                        .text
                        .as_ref()
                        .filter(|t| !t.chars().any(char::is_control))
                    {
                        self.game.input(Input::Text {
                            text: text.to_string(),
                        });
                    }
                }
                if let Some(name) = crate::input::key_name(code) {
                    self.held_keys.retain(|held| held != name);
                    if down {
                        self.held_keys.push(name.to_owned());
                    }
                    self.game.input(Input::Key {
                        code: name.to_owned(),
                        down,
                    });
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let down = state == ElementState::Pressed;
                if self.menu.open {
                    let (width, height, scale) = self.frame_size();
                    if down && button == winit::event::MouseButton::Left {
                        if let Some(choice) = self.menu.hit(self.cursor, width, height, scale) {
                            self.choose(choice, event_loop);
                        }
                    }
                    return;
                }
                if let Some(button) = crate::input::button_number(button) {
                    self.held_buttons.retain(|held| *held != button);
                    if down {
                        self.held_buttons.push(button);
                    }
                    self.game.input(Input::Button { button, down });
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let position = [position.x as f32, position.y as f32];
                let delta = [position[0] - self.cursor[0], position[1] - self.cursor[1]];
                self.cursor = position;
                if let Some(active) = self.active.as_mut() {
                    active.viewer.set_cursor(Some(position));
                }
                if self.menu.open {
                    let (width, height, scale) = self.frame_size();
                    let hover = self.menu.hit(position, width, height, scale);
                    self.menu.set_hover(hover);
                } else if !self.locked {
                    // The game reads the mouse in points, as its GUI.
                    let scale = self.scale();
                    self.game.input(Input::Move {
                        position: [position[0] / scale, position[1] / scale],
                        delta: [delta[0] / scale, delta[1] / scale],
                    });
                }
            }
            WindowEvent::MouseWheel { delta, .. } if !self.menu.open => {
                self.game.input(Input::Wheel {
                    notches: crate::input::notches(delta),
                });
            }
            WindowEvent::RedrawRequested => {
                if let Err(why) = self.frame() {
                    self.error = Some(why);
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _: &ActiveEventLoop,
        _: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        // A locked mouse keeps moving the camera though the cursor stays put.
        if let winit::event::DeviceEvent::MouseMotion { delta } = event {
            if self.locked && !self.menu.open {
                let scale = self.scale();
                self.game.input(Input::Move {
                    position: [self.cursor[0] / scale, self.cursor[1] / scale],
                    delta: [delta.0 as f32, delta.1 as f32],
                });
            }
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(active) = &self.active {
            active.window.request_redraw();
        }
    }
}
