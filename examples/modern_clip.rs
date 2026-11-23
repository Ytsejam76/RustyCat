//! Headless recording of the modern look: runs the game, walks, runs and
//! jumps the cat through the alley with simulated keys, and saves 60 frames
//! a second as PPM images, for turning into a video.
//!
//! cargo run --release --example modern_clip -- <out dir> [scale] [seconds]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread::sleep;
use std::time::Duration;

use rusty_cat::alley_cat::AlleyCat;
use rusty_cat::cga::cga_emu::{CGAEmulator, Framebuffer, HEIGHT, WIDTH};
use rusty_cat::keyboard::KeyboardHandler;
use rusty_cat::modern::{ModernRenderer, View};
use rusty_cat::{config, game_data};
use winit::keyboard::KeyCode;

fn tap(kb: &KeyboardHandler, key: KeyCode, hold_ms: u64) {
    kb.handle_key_event(key, true);
    sleep(Duration::from_millis(hold_ms));
    kb.handle_key_event(key, false);
}

fn save_ppm(path: &Path, rgba: &[u8], w: usize, h: usize) {
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for px in rgba.chunks_exact(4) {
        out.extend_from_slice(&px[..3]);
    }
    std::fs::write(path, out).expect("write image");
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("output directory"));
    let scale: u32 = args.next().map_or(3, |s| s.parse().expect("scale"));
    let seconds: f32 = args.next().map_or(6.0, |s| s.parse().expect("seconds"));
    let save = args.next().is_none_or(|s| s != "--no-images");
    std::fs::create_dir_all(&dir).expect("output directory");

    let config = config::load();
    let exe: Vec<PathBuf> = config.game_exe.clone().into_iter().collect();
    game_data::init_from_candidates(&exe).expect("game data");

    let kb = KeyboardHandler::new();
    let mut gc = CGAEmulator::new();
    let fb: Arc<Framebuffer> = gc.framebuffer();
    fb.set_modern_look(true);
    let game_kb = kb.clone();
    let mut game_config = config.clone();
    game_config.music.enabled = false;
    std::thread::spawn(move || {
        let mut game = AlleyCat::new(&game_config);
        game.main(&mut gc, &game_kb, Arc::new(AtomicBool::new(false)));
    });

    // Title, no joystick, Kid level, go.
    for key in [
        KeyCode::ArrowDown,
        KeyCode::KeyN,
        KeyCode::KeyK,
        KeyCode::ArrowDown,
    ] {
        sleep(Duration::from_millis(2500));
        tap(&kb, key, 150);
    }
    sleep(Duration::from_millis(3000));

    // The keys, on their own thread: (seconds from start, key, pressed).
    let script = [
        (0.5, KeyCode::ArrowRight, true),
        (2.2, KeyCode::ArrowRight, false),
        (2.6, KeyCode::ArrowUp, true),
        (3.0, KeyCode::ArrowUp, false),
        (3.8, KeyCode::ArrowLeft, true),
        (4.6, KeyCode::PageUp, true),
        (4.9, KeyCode::PageUp, false),
        (5.6, KeyCode::ArrowLeft, false),
    ];
    let driver = kb.clone();
    let start = std::time::Instant::now();
    std::thread::spawn(move || {
        for (at, key, pressed) in script {
            let wait = Duration::from_secs_f32(at).saturating_sub(start.elapsed());
            sleep(wait);
            driver.handle_key_event(key, pressed);
        }
    });

    let mut renderer = ModernRenderer::new();
    let (w, h) = (WIDTH * scale as usize, HEIGHT * scale as usize);
    let mut big = vec![0u8; w * h * 4];
    let frame_time = Duration::from_micros(16_667);
    let frames = (seconds * 60.0) as usize;
    let mut log = String::new();
    for i in 0..frames {
        let due = frame_time * i as u32;
        sleep(due.saturating_sub(start.elapsed()));
        let frame = fb.modern_frame();
        renderer.render(&frame, &mut big, &View::fit(w as u32, h as u32));
        if let (Some((cat, rect)), Some((x, _))) = (frame.cat, renderer.cat_drawn_at()) {
            log.push_str(&format!(
                "{:.4} {} {} {:.2} {:?} {:.2}\n",
                start.elapsed().as_secs_f32(),
                cat.x,
                rect.x as f32 + rect.w as f32 / 2.0,
                x,
                cat.pose,
                renderer.stride()
            ));
        }
        if save {
            save_ppm(&dir.join(format!("f{i:04}.ppm")), &big, w, h);
        }
    }
    std::fs::write(dir.join("motion.txt"), log).expect("motion log");
    println!("{frames} frames in {}", dir.display());
    std::process::exit(0);
}
