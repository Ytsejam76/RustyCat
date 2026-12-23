use log::{info, trace};
use pixels::{Pixels, SurfaceTexture};
use rusty_cat::config::Look;
use rusty_cat::modern::{ModernRenderer, Notice, View};
use rusty_cat::sprite_display::{SpriteDisplay, redraw_with_custom_bg};
use rusty_cat::{config, game_data};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use winit::event::{self, ElementState};
use winit::keyboard::PhysicalKey;
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Fullscreen, Icon, Window, WindowId},
};

use rusty_cat::alley_cat::AlleyCat;
use rusty_cat::cga::cga_emu::{CGAEmulator, Framebuffer};
use rusty_cat::keyboard::KeyboardHandler;

include!(concat!(env!("OUT_DIR"), "/icon.rs"));

const TITLE: &str = "Alley Cat: Rusty Paws Edition";

struct SpriteDisplayState {
    saved_game_frame: Vec<u8>,
    viewer: SpriteDisplay,
}

/// How often the window checks for a new frame (~60 Hz).
const FRAME_INTERVAL: Duration = Duration::from_micros(16_667);

/// How often to look for `cat.exe` while it is missing.
const LOOK_AGAIN: Duration = Duration::from_secs(1);

/// The window while there is no game data: it says what is missing, and the
/// game starts once that turns up.
struct Waiting {
    exe_paths: Vec<PathBuf>,
    notice: Notice,
    lines: Vec<String>,
    next_look: Instant,
}

impl Waiting {
    fn new(exe_paths: Vec<PathBuf>) -> Self {
        let lines = Self::lines(&exe_paths);
        Self {
            exe_paths,
            notice: Notice::new(),
            lines,
            next_look: Instant::now() + LOOK_AGAIN,
        }
    }

    /// What to tell the player, the heading first.
    fn lines(exe_paths: &[PathBuf]) -> Vec<String> {
        let name = game_data::EXE_NAME;
        let found = game_data::candidate_paths(exe_paths)
            .into_iter()
            .find(|p| p.is_file());
        // beside the program, however it was started
        let folder = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.display().to_string()))
            .unwrap_or_else(|| "the game's folder".to_string());
        let mut lines = vec![
            format!("{name} is missing"),
            String::new(),
            format!("Rusty Paws needs your own copy of {name}."),
        ];
        match found {
            Some(path) => lines.extend([
                "This one can't be used (see the log):".to_string(),
                path.display().to_string(),
            ]),
            None => lines.extend(["Copy it into this folder:".to_string(), folder]),
        }
        lines.extend([
            "The game then starts by itself.".to_string(),
            String::new(),
            "Ctrl+Y quits.".to_string(),
        ]);
        lines
    }

    /// Look for the data again when due: whether it is loaded now, and
    /// whether what there is to say changed.
    fn look(&mut self, now: Instant) -> (bool, bool) {
        if now < self.next_look {
            return (false, false);
        }
        self.next_look = now + LOOK_AGAIN;
        match game_data::init_from_candidates(&self.exe_paths) {
            Ok(source) => {
                info!("game data loaded from {source}");
                (true, true)
            }
            Err(_) => {
                let lines = Self::lines(&self.exe_paths);
                let changed = lines != self.lines;
                self.lines = lines;
                (false, changed)
            }
        }
    }
}

struct App {
    window: Option<Arc<Window>>,
    window_id: Option<WindowId>,

    initial_width: u32,
    initial_height: u32,
    window_scale: u32,

    last_instant: Instant,
    accumulator: f64,

    keyboard_handler: KeyboardHandler,
    pixels: Option<Pixels<'static>>,
    game_fb: Arc<Framebuffer>,
    fb: Arc<Framebuffer>,
    sprite_display: Option<SpriteDisplayState>,
    ctrl_down: bool,
    alt_down: bool,
    fullscreen: bool,
    pause_flag: Arc<AtomicBool>,

    look: Look,
    /// The modern look's renderer, once its art is loaded.
    modern: Option<ModernRenderer>,
    /// Loads it in the background, from startup: parsing and rasterising
    /// the art takes a while, and the window mustn't freeze.
    modern_loading: Option<std::thread::JoinHandle<ModernRenderer>>,
    /// Set once the game may start: at once in the classic look; in the
    /// modern one when its art is loaded, so the game opens in it rather
    /// than showing the classic screen meanwhile.
    start_game: Arc<AtomicBool>,
    /// Set while the game data is missing.
    waiting: Option<Waiting>,
    /// Size of the pixel buffer.
    canvas: (u32, u32),
    /// Presenting waits for the display's refresh (the modern look, which
    /// moves things every frame and is paced by it).
    vsync: bool,
    /// When to look for a new frame next: a steady beat, whatever the time
    /// spent drawing.
    next_frame: Instant,
    /// The pointer over the start menu: where it is (canvas pixels), the row
    /// it was last over, and the slider being dragged.
    pointer: (f32, f32),
    menu_hover: Option<rusty_cat::menu::Row>,
    menu_drag: Option<rusty_cat::menu::Row>,
}

fn run_game(
    gc: &mut CGAEmulator,
    keyboard_handler: KeyboardHandler,
    config: config::Config,
    pause_flag: Arc<AtomicBool>,
) {
    let mut game = AlleyCat::new(&config);

    game.main(gc, &keyboard_handler, pause_flag);
}

impl App {
    fn new(
        game_fb: Arc<Framebuffer>,
        keyboard_handler: KeyboardHandler,
        width: u32,
        height: u32,
        config: &config::Config,
        pause_flag: Arc<AtomicBool>,
        start_game: Arc<AtomicBool>,
    ) -> Self {
        rusty_cat::modern::keep_pictures_for_runs(config.graphics.cache_keep_runs);
        rusty_cat::modern::limit_picture_cache(config.graphics.cache_max_mb);
        Self {
            window: None,
            window_id: None,
            last_instant: Instant::now(),
            accumulator: 0.0,
            keyboard_handler,

            initial_width: width,
            initial_height: height,
            window_scale: config.window_scale,

            game_fb: Arc::clone(&game_fb),
            fb: game_fb,

            pixels: None,
            sprite_display: None,
            ctrl_down: false,
            alt_down: false,
            fullscreen: config.fullscreen,
            pause_flag,

            look: config.graphics.look,
            modern: None,
            modern_loading: None,
            start_game,
            waiting: None,
            canvas: (width, height),
            vsync: false,
            next_frame: Instant::now(),
            pointer: (0.0, 0.0),
            menu_hover: None,
            menu_drag: None,
        }
    }

    fn init_screen(&mut self, event_loop: &ActiveEventLoop) -> Arc<Window> {
        let scaled_w = self.initial_width * self.window_scale;
        let scaled_h = self.initial_height * self.window_scale;
        let attr = Window::default_attributes()
            .with_title(TITLE.to_string())
            .with_window_icon(Icon::from_rgba(ICON_RGBA.to_vec(), ICON_WIDTH, ICON_HEIGHT).ok()) // Generated by build.rs
            .with_inner_size(winit::dpi::PhysicalSize::new(scaled_w, scaled_h))
            // A window in the modern look shows once its art is ready, not
            // black meanwhile (fullscreen shows black: it takes the screen).
            .with_visible(self.look == Look::Original || self.fullscreen || self.waiting.is_some());

        let window = Arc::new(
            event_loop
                .create_window(attr)
                .expect("failed to create window"),
        );

        let window_size = window.inner_size();
        let surface_texture = SurfaceTexture::new(
            window_size.width + 10,
            window_size.height + 10,
            window.clone(),
        );

        self.window_id = Some(window.id());

        self.last_instant = Instant::now();
        self.accumulator = 0.0;

        let mut pixels = Pixels::new(self.initial_width, self.initial_height, surface_texture)
            .expect("cannot allocate pixels");
        pixels.enable_vsync(false);

        self.pixels = Some(pixels);

        if self.fullscreen {
            window.set_fullscreen(Some(Fullscreen::Borderless(window.current_monitor())));
        }

        window
    }

    fn toggle_sprite_display(&mut self) {
        if self.sprite_display.is_some() {
            self.close_sprite_display();
        } else {
            self.open_sprite_display();
        }
    }

    fn open_sprite_display(&mut self) {
        self.pause_flag.store(true, Ordering::Release);
        let saved_game_frame = self.game_fb.get_framebuffer();

        let viewer = SpriteDisplay::render();
        let viewer_fb = viewer.framebuffer();
        viewer_fb.set_needs_redraw();

        self.fb = Arc::clone(&viewer_fb);
        self.sprite_display = Some(SpriteDisplayState {
            saved_game_frame,
            viewer,
        });

        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn close_sprite_display(&mut self) {
        if let Some(state) = self.sprite_display.take() {
            {
                let mut writer = self.game_fb.get_framebuffer_mut();
                writer.copy_from_slice(&state.saved_game_frame);
            }
            self.game_fb.set_needs_redraw();

            self.fb = Arc::clone(&self.game_fb);
        }

        self.pause_flag.store(false, Ordering::Release);

        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    /// The game data is there: load the art and let the game start (at once
    /// in the classic look, else when the art is ready).
    fn begin(&mut self, window: &Window) {
        let size = window.inner_size();
        self.load_modern(View::fit(size.width, size.height));
        if self.look == Look::Original {
            self.start_game.store(true, Ordering::Release);
        }
        window.request_redraw();
    }

    /// Start loading the modern look's art for `view`.
    fn load_modern(&mut self, view: View) {
        self.modern_loading = Some(std::thread::spawn(move || {
            let started = Instant::now();
            let mut renderer = ModernRenderer::new();
            renderer.prepare(&view);
            info!("modern look ready in {:?}", started.elapsed());
            renderer
        }));
    }

    /// The modern renderer, if its art has finished loading.
    fn modern_ready(&mut self) -> bool {
        if self.modern.is_none()
            && self
                .modern_loading
                .as_ref()
                .is_some_and(std::thread::JoinHandle::is_finished)
        {
            let loader = self.modern_loading.take().expect("checked");
            self.modern = loader.join().ok();
            // Even if it failed: the game then shows in the classic look.
            self.start_game.store(true, Ordering::Release);
            if let Some(window) = &self.window {
                window.set_visible(true);
                window.request_redraw();
            }
        }
        self.modern.is_some()
    }

    fn toggle_look(&mut self) {
        self.look = self.look.toggled();
        self.game_fb.set_modern_look(self.look == Look::Modern);
        info!("look: {:?}", self.look);
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    /// Size the pixel buffer for what's about to be drawn; true if it
    /// changed, so the frame must be drawn in full.
    fn fit_canvas(&mut self, modern: bool) -> bool {
        let wanted = match (&self.window, modern) {
            (Some(window), true) => {
                let size = window.inner_size();
                (size.width.max(1), size.height.max(1))
            }
            _ => (self.initial_width, self.initial_height),
        };
        if wanted == self.canvas {
            return false;
        }
        let pixels = self.pixels.as_mut().expect("pixels not initialized");
        pixels
            .resize_buffer(wanted.0, wanted.1)
            .expect("resize_buffer failed");
        self.canvas = wanted;
        true
    }

    /// What the pointer does to the start menu, if it is on it: a hover or
    /// (`pressed`) a click, a slider dragged.
    fn menu_pointer(&mut self, pressed: bool) -> Option<rusty_cat::menu::Input> {
        use rusty_cat::menu::Input;
        let (row, slider) = self
            .modern
            .as_ref()?
            .menu_at(self.pointer.0, self.pointer.1)?;
        if pressed {
            return Some(match slider {
                Some(at) => {
                    self.menu_drag = Some(row);
                    Input::Drag(row, at)
                }
                None => Input::Click(row),
            });
        }
        if let (Some(dragged), Some(at)) = (self.menu_drag, slider)
            && dragged == row
        {
            return Some(Input::Drag(row, at));
        }
        if self.menu_hover == Some(row) {
            return None;
        }
        self.menu_hover = Some(row);
        Some(Input::Hover(row))
    }

    /// What the game has asked of the window.
    fn do_requests(&mut self, event_loop: &ActiveEventLoop) {
        use rusty_cat::cga::cga_emu::UiRequest;
        for request in self.game_fb.take_requests() {
            match request {
                UiRequest::Fullscreen(on) if on != self.fullscreen => self.toggle_fullscreen(),
                UiRequest::Look(look) if look != self.look => self.toggle_look(),
                UiRequest::Quit => event_loop.exit(),
                _ => {}
            }
        }
    }

    fn toggle_fullscreen(&mut self) {
        self.fullscreen = !self.fullscreen;
        self.game_fb.set_fullscreen(self.fullscreen);
        if let Some(window) = &self.window {
            if self.fullscreen {
                window.set_fullscreen(Some(Fullscreen::Borderless(window.current_monitor())));
            } else {
                window.set_fullscreen(None);
                let _ = window.request_inner_size(winit::dpi::PhysicalSize::new(
                    self.initial_width * self.window_scale,
                    self.initial_height * self.window_scale,
                ));
            }
            window.request_redraw();
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let window = self.init_screen(event_loop);
            if self.waiting.is_none() {
                self.begin(&window);
            } else {
                window.request_redraw();
            }
            self.window = Some(window);
            info!("window created, entering main loop");
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if Some(id) != self.window_id {
            return;
        }

        match event {
            WindowEvent::CloseRequested => {
                info!("close requested");
                self.pause_flag.store(false, Ordering::Release);
                self.keyboard_handler
                    .handle_key_event(winit::keyboard::KeyCode::ControlLeft, true);
                self.keyboard_handler
                    .handle_key_event(winit::keyboard::KeyCode::KeyY, true);
                event_loop.exit();
            }

            WindowEvent::KeyboardInput {
                event:
                    event::KeyEvent {
                        physical_key: PhysicalKey::Code(key_code),
                        state,
                        ..
                    },
                ..
            } => {
                if let Some(view) = self.sprite_display.as_mut()
                    && state == ElementState::Pressed
                {
                    match key_code {
                        winit::keyboard::KeyCode::ArrowRight => {
                            view.viewer.next_page();
                            if let Some(window) = &self.window {
                                window.request_redraw();
                            }
                            return;
                        }
                        winit::keyboard::KeyCode::ArrowLeft => {
                            view.viewer.prev_page();
                            if let Some(window) = &self.window {
                                window.request_redraw();
                            }
                            return;
                        }
                        _ => {}
                    }
                }

                // The start menu hears the arrows, Enter and Esc.
                if state == ElementState::Pressed
                    && !self.alt_down
                    && !self.ctrl_down
                    && let Some(input) = menu_key(key_code)
                {
                    self.keyboard_handler.push_menu(input);
                }

                // With no game there is only quitting and the window's size:
                // the rest would need the data.
                if self.waiting.is_some() {
                    use winit::keyboard::KeyCode as K;
                    let pressed = state == ElementState::Pressed;
                    match key_code {
                        K::ControlLeft | K::ControlRight => self.ctrl_down = pressed,
                        K::KeyY if pressed && self.ctrl_down => event_loop.exit(),
                        K::Enter | K::NumpadEnter
                            if pressed && (self.alt_down || self.ctrl_down) =>
                        {
                            self.toggle_fullscreen();
                        }
                        _ => {}
                    }
                    return;
                }

                if state == ElementState::Pressed {
                    use winit::keyboard::KeyCode as K;
                    let scene = match key_code {
                        K::F1 => Some(1),
                        K::F2 => Some(2),
                        K::F3 => Some(3),
                        K::F4 => Some(4),
                        K::F5 => Some(5),
                        K::F6 => Some(6),
                        K::F7 => Some(7),
                        K::F8 => Some(0),
                        K::F11 => Some(rusty_cat::keyboard::BONUS_REQUEST),
                        _ => None,
                    };
                    if let Some(scene) = scene {
                        self.keyboard_handler.request_room(scene);
                        return;
                    }
                }

                if state == ElementState::Pressed && key_code == winit::keyboard::KeyCode::F9 {
                    self.toggle_sprite_display();
                    return;
                }

                if state == ElementState::Pressed && key_code == winit::keyboard::KeyCode::F10 {
                    self.toggle_look();
                    return;
                }

                if state == ElementState::Pressed
                    && (self.alt_down || self.ctrl_down)
                    && matches!(
                        key_code,
                        winit::keyboard::KeyCode::Enter | winit::keyboard::KeyCode::NumpadEnter
                    )
                {
                    self.toggle_fullscreen();
                    return;
                }

                if state == ElementState::Pressed
                    && self.ctrl_down
                    && key_code == winit::keyboard::KeyCode::KeyY
                {
                    info!("CTRL+Y detected, exiting");
                    event_loop.exit();
                }

                self.keyboard_handler
                    .handle_key_event(key_code, state == ElementState::Pressed);

                if matches!(
                    key_code,
                    winit::keyboard::KeyCode::ControlLeft | winit::keyboard::KeyCode::ControlRight
                ) {
                    self.ctrl_down = state == ElementState::Pressed;
                }

                trace!("keyboard event: {:?}", event);
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = (position.x as f32, position.y as f32);
                if let Some(input) = self.menu_pointer(false) {
                    self.keyboard_handler.push_menu(input);
                }
            }

            WindowEvent::MouseInput {
                state,
                button: event::MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => {
                    if let Some(input) = self.menu_pointer(true) {
                        self.keyboard_handler.push_menu(input);
                    }
                }
                ElementState::Released => self.menu_drag = None,
            },

            WindowEvent::CursorLeft { .. } => {
                self.menu_hover = None;
                self.menu_drag = None;
            }

            WindowEvent::ModifiersChanged(mods) => {
                self.ctrl_down = mods.state().control_key();
                self.alt_down = mods.state().alt_key();
            }

            WindowEvent::RedrawRequested => {
                if self.window.is_none() {
                    return;
                }
                if self.waiting.is_some() {
                    self.fit_canvas(true);
                    let view = View::fit(self.canvas.0, self.canvas.1);
                    let pixels = self.pixels.as_mut().expect("pixels not initialized");
                    let waiting = self.waiting.as_mut().expect("checked");
                    waiting
                        .notice
                        .draw(pixels.frame_mut(), &view, &waiting.lines);
                    let _ = pixels.render();
                    return;
                }
                // Clear before rendering, so a frame drawn meanwhile is
                // picked up next time. A redraw the game didn't ask for
                // (resize, expose) always presents.
                let asked = self.fb.needs_redraw();
                self.fb.clear_needs_redraw();

                // Until its art is loaded, the modern look shows the original.
                let modern = self.look == Look::Modern
                    && self.sprite_display.is_none()
                    && self.modern_ready();
                let resized = self.fit_canvas(modern);
                let view = View::fit(self.canvas.0, self.canvas.1);
                let pixels = self.pixels.as_mut().expect("pixels not initialized");
                if self.vsync != modern {
                    self.vsync = modern;
                    pixels.enable_vsync(modern);
                }

                if let Some(view) = &self.sprite_display {
                    redraw_with_custom_bg(&self.fb, pixels, view.viewer.mask());
                    let _ = pixels.render();
                } else if modern {
                    let renderer = self.modern.as_mut().expect("ready");
                    renderer.render(&self.fb.modern_frame(), pixels.frame_mut(), &view);
                    for effect in renderer.take_sounds() {
                        self.fb.heard(effect);
                    }
                    let _ = pixels.render();
                } else {
                    self.fb.redraw(pixels, !asked || resized);
                }
            }

            winit::event::WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    let pixels = self.pixels.as_mut().expect("pixels not initialized");

                    pixels
                        .resize_surface(size.width, size.height)
                        .expect("resize_surface failed");
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }
            }

            winit::event::WindowEvent::ScaleFactorChanged {
                mut inner_size_writer,
                ..
            } => {
                // Accept whatever size winit/OS wants, then sync pixels to it.
                let size = self.window.as_ref().expect("window").inner_size();
                let _ = inner_size_writer.request_inner_size(size);
                if size.width > 0 && size.height > 0 {
                    let pixels = self.pixels.as_mut().expect("pixels not initialized");

                    pixels
                        .resize_surface(size.width, size.height)
                        .expect("resize_surface failed");
                }
            }

            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.do_requests(event_loop);
        if let Some(waiting) = &mut self.waiting {
            let (found, changed) = waiting.look(Instant::now());
            let next = waiting.next_look;
            if found {
                self.waiting = None;
            }
            match self.window.clone() {
                Some(window) if found => self.begin(&window),
                Some(window) if changed => window.request_redraw(),
                _ => {}
            }
            if !found {
                event_loop.set_control_flow(ControlFlow::WaitUntil(next));
                return;
            }
        }
        // Picks up the art when loaded (and so starts the game), whatever
        // the look by then.
        let just_loaded = self.modern.is_none() && self.modern_ready();
        // The game runs on its own thread; check for a new frame about 60
        // times a second and only render when it drew something.
        // The modern look also draws between the game's frames, while things
        // glide from one position to the next.
        let gliding = self.look == Look::Modern
            && self.sprite_display.is_none()
            && (just_loaded || self.modern.as_ref().is_some_and(ModernRenderer::animating));
        if let Some(ref window) = self.window
            && (self.fb.needs_redraw() || gliding)
        {
            window.request_redraw();
        }
        if gliding && self.vsync {
            // Presenting waits for the display: draw again straight away.
            event_loop.set_control_flow(ControlFlow::Poll);
            return;
        }
        let now = Instant::now();
        if self.next_frame <= now {
            self.next_frame += FRAME_INTERVAL;
            if self.next_frame <= now {
                self.next_frame = now + FRAME_INTERVAL;
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
    }
}

/// What a key does to the start menu.
fn menu_key(key: winit::keyboard::KeyCode) -> Option<rusty_cat::menu::Input> {
    use rusty_cat::menu::Input;
    use winit::keyboard::KeyCode as K;
    match key {
        K::ArrowUp => Some(Input::Up),
        K::ArrowDown => Some(Input::Down),
        K::ArrowLeft => Some(Input::Left),
        K::ArrowRight => Some(Input::Right),
        K::Enter | K::NumpadEnter => Some(Input::Enter),
        K::Escape => Some(Input::Back),
        _ => None,
    }
}

/// Value of `--exe <path>` / `--exe=<path>` on the command line, if any.
fn exe_arg() -> Option<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--exe" {
            return args.next().map(PathBuf::from);
        }
        if let Some(path) = arg.to_str().and_then(|a| a.strip_prefix("--exe=")) {
            return Some(PathBuf::from(path));
        }
    }
    None
}

fn main() -> Result<(), winit::error::EventLoopError> {
    let config = config::load();

    // --clear-cache: forget the pictures the modern look has stored, then
    // carry on; they are drawn again as needed.
    if std::env::args_os().any(|a| a == "--clear-cache") {
        match rusty_cat::modern::clear_cache() {
            Ok(0) => eprintln!("picture cache: nothing to clear"),
            Ok(_) => eprintln!("picture cache cleared (the high score is kept)"),
            Err(e) => eprintln!("picture cache: could not clear it: {e}"),
        }
    }
    if std::env::args_os().any(|a| a == "--reset-highscore") {
        match rusty_cat::modern::reset_high_score() {
            Ok(true) => eprintln!("high score reset"),
            Ok(false) => eprintln!("high score: none was stored"),
            Err(e) => eprintln!("high score: could not reset it: {e}"),
        }
    }

    // --cache-info: say what the cache holds, and stop there.
    if std::env::args_os().any(|a| a == "--cache-info") {
        match rusty_cat::modern::cache_report() {
            Ok(report) => print!("{report}"),
            Err(e) => eprintln!("picture cache: could not read it: {e}"),
        }
        return Ok(());
    }

    config.logging();

    // Original game data: --exe <path> takes precedence over the config file.
    let mut exe_paths: Vec<PathBuf> = exe_arg().into_iter().collect();
    exe_paths.extend(config.game_exe.clone());
    // Without it the window still opens, and says what is missing.
    let waiting = match game_data::init_from_candidates(&exe_paths) {
        Ok(source) => {
            info!("game data loaded from {source}");
            None
        }
        Err(err) => {
            eprintln!("{err:#}");
            Some(Waiting::new(exe_paths))
        }
    };

    info!("starting up");
    let event_loop = EventLoop::new()?;
    let keyboard_handler = KeyboardHandler::new();
    let pause_flag = Arc::new(AtomicBool::new(false));
    let start_game = Arc::new(AtomicBool::new(false));
    let mut gc = CGAEmulator::new();
    let game_fb = gc.framebuffer();

    let mut app = App::new(
        Arc::clone(&game_fb),
        keyboard_handler.clone(),
        gc.width() as u32,
        gc.height() as u32,
        &config,
        Arc::clone(&pause_flag),
        Arc::clone(&start_game),
    );
    app.waiting = waiting;

    game_fb.set_modern_look(config.graphics.look == Look::Modern);
    game_fb.set_fullscreen(config.fullscreen);
    let game_config = config.clone();
    let pause_flag_thread = Arc::clone(&pause_flag);
    let _ = std::thread::spawn(move || {
        while !start_game.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(10));
        }
        info!("game starting");
        run_game(&mut gc, keyboard_handler, game_config, pause_flag_thread);
        info!("game thread exiting");
    });

    event_loop.run_app(&mut app)?;

    rusty_cat::modern::save_cache_counts();
    info!("shutting down");
    Ok(())
}
