//! The start menu's three screens over the title, as PPM images.
//!
//! cargo run --release --example menu_shot -- <out dir> [width]

use std::path::PathBuf;

use rusty_cat::cga::cga_emu::Framebuffer;
use rusty_cat::menu::{Input, Menu, Row, Settings};
use rusty_cat::modern::menu_panel::MenuPanel;
use rusty_cat::modern::{ModernRenderer, View};
use rusty_cat::{config, game_data};

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("an output directory"));
    let width: u32 = args.next().map_or(1360, |w| w.parse().expect("a width"));
    let height = width * 9 / 16;
    std::fs::create_dir_all(&dir).expect("output directory");

    if let Some(exe) = config::load().game_exe {
        game_data::init_from_candidates(&[exe]).expect("the game's data");
    }
    let fb = Framebuffer::new();
    fb.set_title(true);
    let mut renderer = ModernRenderer::new();
    let view = View::fit(width, height);
    let mut panel = MenuPanel::new();
    let mut menu = Menu::new(
        0,
        Settings {
            fullscreen: false,
            modern: true,
            effects_on: true,
            effects_volume: 10,
            music_on: true,
            music_volume: 5,
        },
    );

    let screens: [(&str, &[Input]); 3] = [
        ("main", &[]),
        (
            "config",
            &[Input::Click(Row::Config), Input::Hover(Row::EffectsVolume)],
        ),
        ("confirm", &[Input::Click(Row::ResetScore)]),
    ];
    for (name, inputs) in screens {
        for &i in inputs {
            menu.input(i);
        }
        renderer.prepare(&view);
        let mut out = vec![0u8; (width * height * 4) as usize];
        renderer.render(&fb.modern_frame(), &mut out, &view);
        panel.draw(&mut out, &view, &menu);
        let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
        for px in out.chunks_exact(4) {
            ppm.extend_from_slice(&px[..3]);
        }
        std::fs::write(dir.join(format!("{name}.ppm")), ppm).expect("write");
    }
}
