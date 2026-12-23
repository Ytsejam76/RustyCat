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
    println!("{name}: cat {:?} mice {:?}", frame.cat, frame.mice);
    for (line, garments) in frame.laundry.iter().enumerate() {
        let row: Vec<String> = garments
            .iter()
            .map(|g| format!("{}{:?}", g.x, g.kind))
            .collect();
        println!("  line {line}: {}", row.join(" "));
    }
}

/// How often the modern look finds the cat, polled every 5 ms for `secs`:
/// a frame without it shows the original sprite.
fn poll(fb: &Framebuffer, what: &str, secs: f32) {
    let (mut found, mut lost, mut poses) = (0, 0, std::collections::BTreeMap::new());
    let start = std::time::Instant::now();
    while start.elapsed().as_secs_f32() < secs {
        match fb.modern_frame().cat {
            Some((cat, _)) => {
                found += 1;
                *poses.entry(format!("{:?}", cat.pose)).or_insert(0) += 1;
            }
            None => lost += 1,
        }
        sleep(Duration::from_millis(5));
    }
    println!("poll {what}: cat found {found}, lost {lost}, poses {poses:?}");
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
    // The game caps the cat's speed in the modern look, as the window does.
    fb.set_modern_look(true);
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
    if std::env::var_os("SHOT_TITLE").is_some() {
        // The title cat, drawn 30 times a second: how often its gait flips.
        let view = View::fit(960, 600);
        let mut out = vec![0u8; 960 * 600 * 4];
        let (mut flips, mut last, mut frames) = (0, None, 0);
        let mut trace = Vec::new();
        let start = std::time::Instant::now();
        while start.elapsed().as_secs_f32() < 3.0 {
            renderer.render(&fb.modern_frame(), &mut out, &view);
            let r = renderer.shown_running();
            if let (Some((dx, _)), Some((c, _))) = (renderer.cat_drawn_at(), fb.modern_frame().cat)
            {
                trace.push((
                    start.elapsed().as_secs_f32(),
                    dx,
                    c.x,
                    c.speed,
                    format!("{:?}", c.pose),
                ));
            }
            if last.is_some_and(|l| l != r) {
                flips += 1;
            }
            last = Some(r);
            frames += 1;
            sleep(Duration::from_millis(33));
        }
        println!("title: {frames} frames, gait flips {flips}");
        for (t, dx, gx, speed, pose) in trace {
            println!("trace {t:.3} drawn {dx:.1} game {gx} speed {speed} {pose}");
        }
    }

    // Title, no joystick, Kid level, go.
    for key in [
        KeyCode::ArrowDown,
        KeyCode::KeyN,
        KeyCode::KeyK,
        KeyCode::ArrowDown,
    ] {
        sleep(Duration::from_millis(2500));
        tap(&kb, key, 150);
        if std::env::var_os("SHOT_PROMPTS").is_some() {
            sleep(Duration::from_millis(600));
            shoot(
                &fb,
                &mut renderer,
                &dir,
                &format!("0_prompt_{key:?}"),
                scale,
            );
        }
    }
    sleep(Duration::from_millis(3000));

    shoot(&fb, &mut renderer, &dir, "0_start", scale);
    if let Some(n) = std::env::var("SHOT_ROOM")
        .ok()
        .and_then(|n| n.parse::<u8>().ok())
    {
        // Jump straight to scene `n` (as F1 to F7 do) and shoot it.
        kb.request_room(n);
        sleep(Duration::from_millis(2500));
        shoot(&fb, &mut renderer, &dir, &format!("room_{n}"), scale);
        return;
    }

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
    if std::env::var_os("SHOT_STRIDE").is_some() {
        // Render at 60 fps while walking; report the leg cycles per second
        // and the ground covered.
        let view = View::fit(960, 600);
        let mut out = vec![0u8; 960 * 600 * 4];
        // SHOT_RIGHT: from the left edge, across to the right (room to run).
        let key = if std::env::var_os("SHOT_RIGHT").is_some() {
            kb.handle_key_event(KeyCode::ArrowLeft, true);
            sleep(Duration::from_millis(4000));
            kb.handle_key_event(KeyCode::ArrowLeft, false);
            sleep(Duration::from_millis(1500));
            KeyCode::ArrowRight
        } else {
            KeyCode::ArrowLeft
        };
        kb.handle_key_event(key, true);
        let (mut turns, mut last, mut x0, mut x1) = (0.0f32, None::<f32>, None, None);
        let mut walk_time = 0.0f32;
        let mut saved = 0;
        let mut bare_renderer = ModernRenderer::new();
        let mut under = vec![0u8; 960 * 600 * 4];
        let start = std::time::Instant::now();
        let mut speeds = std::collections::BTreeMap::new();
        while start.elapsed().as_secs_f32() < 3.0 {
            let frame = fb.modern_frame();
            renderer.render(&frame, &mut out, &view);
            if std::env::var_os("SHOT_CATONLY").is_some() && saved < 150 {
                // The same frame without the cat, from a second renderer (so
                // the first keeps its motion): the difference is the cat alone.
                let bare = rusty_cat::cga::cga_emu::ModernFrame {
                    menu: None,
                    vram: frame.vram.clone(),
                    palette: frame.palette,
                    background: frame.background,
                    cat: None,
                    mice: frame.mice.clone(),
                    hole_mice: frame.hole_mice.clone(),
                    eating: frame.eating,
                    dog: frame.dog,
                    arrow: frame.arrow,
                    game_room: frame.game_room,
                    text: frame.text.clone(),
                    hearts: frame.hearts.clone(),
                    heads: frame.heads.clone(),
                    bonus: frame.bonus,
                    cupids: frame.cupids.clone(),
                    creatures: frame.creatures.clone(),
                    presents: frame.presents.clone(),
                    laundry: frame.laundry.clone(),
                    badges: frame.badges.clone(),
                    dirt: frame.dirt.clone(),
                    alley: frame.alley,
                    title: frame.title,
                    fence: frame.fence,
                    fence_image: frame.fence_image.clone(),
                    bins: frame.bins.clone(),
                    bin_pop: frame.bin_pop,
                    thrown: frame.thrown,
                    pool: frame.pool.clone(),
                    couple: frame.couple,
                    room: frame.room.clone(),
                    library: frame.library,
                    aviary: frame.aviary,
                    dancers: frame.dancers.clone(),
                    broom: frame.broom,
                    footprints: frame.footprints.clone(),
                    dive: frame.dive,
                    sleeping_dogs: frame.sleeping_dogs.clone(),
                    bowls: frame.bowls.clone(),
                    caught: frame.caught.clone(),
                };
                bare_renderer.render(&bare, &mut under, &view);
                let mask: Vec<u8> = out
                    .chunks_exact(4)
                    .zip(under.chunks_exact(4))
                    .flat_map(|(a, b)| {
                        let v = if a[..3] != b[..3] { 255 } else { 0 };
                        [v, v, v, 255]
                    })
                    .collect();
                save_ppm(&dir.join(format!("cat_{saved:03}.ppm")), &mask, 960, 600);
                println!(
                    "catframe {saved} t {:.3} art {:?} x {:?}",
                    start.elapsed().as_secs_f32(),
                    renderer.shown_art(),
                    renderer.cat_drawn_at().map(|(x, _)| x)
                );
                saved += 1;
            }
            let walking = frame
                .cat
                .is_some_and(|(c, _)| c.pose == rusty_cat::scene::CatPose::Walk && c.speed < 5);
            if let Some((cat, _)) = frame.cat {
                *speeds.entry(cat.speed).or_insert(0) += 1;
                if walking {
                    x0.get_or_insert(cat.x);
                    x1 = Some(cat.x);
                }
            }
            if std::env::var_os("SHOT_FRAMES").is_some() && saved < 90 {
                save_ppm(&dir.join(format!("seq_{saved:03}.ppm")), &out, 960, 600);
                saved += 1;
            }
            if std::env::var_os("SHOT_FRAMES").is_some() {
                println!(
                    "frame {:.2}s x {:?} speed {:?} running {} stride {:.2} art {:?}",
                    start.elapsed().as_secs_f32(),
                    renderer.cat_drawn_at().map(|(x, _)| x),
                    frame.cat.map(|(c, _)| c.speed),
                    renderer.shown_running(),
                    renderer.stride(),
                    renderer.shown_art()
                );
            }
            let s = renderer.stride();
            if let (Some(l), true) = (last, walking) {
                let d = (s - l).rem_euclid(std::f32::consts::TAU);
                turns += d / std::f32::consts::TAU;
                walk_time += 0.016;
            }
            last = Some(s);
            sleep(Duration::from_millis(16));
        }
        kb.handle_key_event(key, false);
        let t = start.elapsed().as_secs_f32();
        println!(
            "stride: walking {walk_time:.2} s of {t:.1}: {:.2} cycles ({:.2}/s); cat x {:?} -> {:?}; speeds {speeds:?}",
            turns,
            turns / walk_time.max(0.01),
            x0,
            x1
        );
    }
    if std::env::var_os("SHOT_POLL").is_some() {
        poll(&fb, "standing", 6.0);
        kb.handle_key_event(KeyCode::ArrowLeft, true);
        poll(&fb, "walking", 3.0);
        kb.handle_key_event(KeyCode::ArrowLeft, false);
        poll(&fb, "stopped", 6.0);
    }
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
