//! Headless check of the modern look: runs the game, walks and jumps the cat
//! through the alley with simulated keys, and saves the screen in both looks
//! as PPM images.
//!
//! cargo run --release --example modern_shot -- <out dir> [scale]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread::sleep;
use std::time::Duration;

use rusty_cat::alley_cat::AlleyCat;
use rusty_cat::cga::cga_emu::{CGAEmulator, Framebuffer, HEIGHT, WIDTH, convert_cga_to_rgba};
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

fn shoot(fb: &Framebuffer, renderer: &mut ModernRenderer, dir: &Path, name: &str, scale: u32) {
    let frame = fb.modern_frame();
    let mut small = vec![0u8; WIDTH * HEIGHT * 4];
    let original = fb.get_framebuffer();
    convert_cga_to_rgba(&original, &mut small, frame.palette, frame.background);
    save_ppm(
        &dir.join(format!("{name}_original.ppm")),
        &small,
        WIDTH,
        HEIGHT,
    );

    // The screen the modern look draws over: the original without its cat.
    let mut under = vec![0u8; WIDTH * HEIGHT * 4];
    convert_cga_to_rgba(&frame.vram[..], &mut under, frame.palette, frame.background);
    save_ppm(
        &dir.join(format!("{name}_under.ppm")),
        &under,
        WIDTH,
        HEIGHT,
    );

    let (w, h) = (WIDTH * scale as usize, HEIGHT * scale as usize);
    let mut big = vec![0u8; w * h * 4];
    renderer.render(&frame, &mut big, &View::fit(w as u32, h as u32));
    save_ppm(&dir.join(format!("{name}_modern.ppm")), &big, w, h);
    println!("{name}: cat {:?}", frame.cat);
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("output directory"));
    let scale: u32 = args.next().map_or(3, |s| s.parse().expect("scale"));
    std::fs::create_dir_all(&dir).expect("output directory");

    let config = config::load();
    let exe: Vec<PathBuf> = config.game_exe.clone().into_iter().collect();
    game_data::init_from_candidates(&exe).expect("game data");

    let kb = KeyboardHandler::new();
    let mut gc = CGAEmulator::new();
    let fb: Arc<Framebuffer> = gc.framebuffer();
    let game_kb = kb.clone();
    let mut game_config = config.clone();
    game_config.music.enabled = false;
    std::thread::spawn(move || {
        let mut game = AlleyCat::new(&game_config);
        game.main(&mut gc, &game_kb, Arc::new(AtomicBool::new(false)));
    });

    let mut renderer = ModernRenderer::new();
    sleep(Duration::from_millis(2000));
    shoot(&fb, &mut renderer, &dir, "0_title", scale);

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

    shoot(&fb, &mut renderer, &dir, "0_start", scale);

    kb.handle_key_event(KeyCode::ArrowRight, true);
    for i in 0..4 {
        sleep(Duration::from_millis(350));
        shoot(&fb, &mut renderer, &dir, &format!("1_walk{i}"), scale);
    }
    kb.handle_key_event(KeyCode::ArrowRight, false);

    sleep(Duration::from_millis(1500));
    shoot(&fb, &mut renderer, &dir, "2_idle", scale);
    // Standing on, it sits down, then washes.
    sleep(Duration::from_millis(1300));
    shoot(&fb, &mut renderer, &dir, "2_idle_sit", scale);
    sleep(Duration::from_millis(3700));
    shoot(&fb, &mut renderer, &dir, "2_idle_wash", scale);
    if std::env::var_os("SHOT_BURST").is_some() {
        for i in 0..30 {
            sleep(Duration::from_millis(200));
            shoot(
                &fb,
                &mut renderer,
                &dir,
                &format!("2_idle_burst{i:02}"),
                scale,
            );
        }
    }

    kb.handle_key_event(KeyCode::ArrowUp, true);
    for i in 0..4 {
        sleep(Duration::from_millis(150));
        shoot(&fb, &mut renderer, &dir, &format!("3_jump{i}"), scale);
    }
    kb.handle_key_event(KeyCode::ArrowUp, false);

    kb.handle_key_event(KeyCode::ArrowLeft, true);
    for i in 0..3 {
        sleep(Duration::from_millis(300));
        shoot(&fb, &mut renderer, &dir, &format!("4_left{i}"), scale);
    }
    kb.handle_key_event(KeyCode::ArrowLeft, false);
    std::process::exit(0);
}
