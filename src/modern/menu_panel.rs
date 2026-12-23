//! The start menu and the settings, drawn in the modern look: a framed panel
//! over the title, as big as its content needs.
//!
//! Everything is laid out in ems (one em is the size of the labels) from the
//! menu's state, so the panel has no size of its own: it is made to fit its
//! rows, and the em is chosen so the tallest screen fits under the logo. The
//! frame, the paw, the arrows, the bars and the key caps are vector shapes
//! (one SVG, drawn at the screen's scale); the words are set over it in
//! Comic Neue Bold, and the headings in Luckiest Guy.

use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use super::text::{Lettering, Typeface};
use super::{Art, View};
use crate::cga::cga_emu::HEIGHT;
use crate::menu::{LEVELS, Menu, Row, Screen, Section, VOLUME_STEPS};

/// The paw that marks the picked row (its own page: 24 by 20).
const PAW: &str = include_str!("../../assets/modern/menu/paw.svg");
const PAW_PAGE: (f32, f32) = (24.0, 20.0);

/// The arrows, four pictures side by side on a page of 64 by 16: left, right,
/// up, down.
const ARROWS: &str = include_str!("../../assets/modern/menu/arrows.svg");
const ARROW_PAGE: f32 = 16.0;

#[derive(Clone, Copy)]
enum Arrow {
    Left,
    Right,
    Up,
    Down,
}

// The colours.
const AMBER: &str = "#f59e0b";
const AMBER_DARK: &str = "#b45309";
const LINE: &str = "#d97706";
const YELLOW: &str = "#fde047";
const NIGHT: &str = "#0b1120";
const RIM: &str = "#050811";
const RULE: &str = "#3a4466";
const OFF: &str = "#2a3350";
const CREAM: [u8; 3] = [0xf3, 0xea, 0xd2];
const YELLOW_RGB: [u8; 3] = [0xfd, 0xe0, 0x47];
const DIM: [u8; 3] = [0x8e, 0x98, 0xad];
const CYAN: [u8; 3] = [0x67, 0xe8, 0xf9];
const GOLD: [u8; 3] = [0xfb, 0xbf, 0x24];
const HEADING_EDGE: [u8; 3] = [0x7c, 0x3a, 0x06];
const HEADING_SHADOW: [u8; 3] = [0x3a, 0x1a, 0x04];

/// How opaque the panel's night is.
const NIGHT_OPACITY: f32 = 0.85;
/// How much of an arrow's light is left when its row isn't the picked one.
const DIM_ARROW: f32 = 0.55;

// The frame, drawn in the size of the labels: its parts are sized as
// 1/15 of an em (the design it was drawn in had 15-unit labels).
const U: f32 = 1.0 / 15.0;
const BORDER: f32 = 4.0 * U;
const RIM_WIDTH: f32 = 2.0 * U;
const INNER_INSET: f32 = 8.0 * U;
const INNER_WIDTH: f32 = 2.0 * U;
/// How far the cat's ears on the top corners stand above the border (they
/// are drawn in the margin).
const EARS: f32 = 30.0 * U;
const FOOT: f32 = 12.0 * U;

// The layout, in ems.
const PAD_X: f32 = 2.2;
const PAD_Y: f32 = 1.5;
/// Room left of the labels for the paw and its chevron.
const CURSOR: f32 = 2.8;
const PAW_WIDTH: f32 = 1.5;
const ROW: f32 = 1.55;
const SECTION: f32 = 1.35;
const SECTION_SIZE: f32 = 0.62;
const GAP: f32 = 1.4;
const SMALL_GAP: f32 = 0.5;
const HEADING_SIZE: f32 = 1.9;
const HEADING_GAP: f32 = 1.3;
const HINT_SIZE: f32 = 0.66;
const NOTE_SIZE: f32 = 0.72;
/// An arrow's picture is a square of this many ems; the arrow is drawn in its
/// middle.
const ARROW_CELL: f32 = 1.0;
const ARROW_GAP: f32 = 0.25;
const BAR_SEGMENT: (f32, f32) = (0.5, 0.62);
const BAR_PITCH: f32 = 0.6;
const KEY_HEIGHT: f32 = 1.0;
const KEY_GAP: f32 = 0.35;
const HINT_GAP: f32 = 1.6;
const FOOTER_RULE: f32 = 0.1;

/// The panel's share of the screen's height it may stand tall at most, and the
/// largest the em is allowed to be, in world units.
const BIGGEST_EM: f32 = 6.5;
/// The least an em may be, in screen pixels: smaller, the words are hard to
/// read, so the panel grows over the title instead.
const LEAST_EM_PX: f32 = 16.0;
/// Between the logo and the panel (in ems), and under it (world units).
const UNDER_LOGO: f32 = 1.6;
const BOTTOM_MARGIN: f32 = 3.0;

/// A line of words to set.
struct Words {
    text: String,
    /// Where the line starts, and its baseline.
    at: (f32, f32),
    size: f32,
    face: Typeface,
    colour: [u8; 3],
}

/// What a key hint shows on its cap.
#[derive(Clone, Copy)]
enum Keycap {
    UpDown,
    LeftRight,
    Word(&'static str),
}

/// The panel as laid out: its size, the shapes and the words, and where each
/// row is.
pub struct Layout {
    pub width: f32,
    pub height: f32,
    shapes: String,
    words: Vec<Words>,
    /// Each row's place: left, top, right, bottom.
    pub rows: Vec<(Row, [f32; 4])>,
    /// Each slider's track: left, right, and the row's top and bottom.
    pub sliders: Vec<(Row, [f32; 4])>,
}

/// What the layout needs to know of the fonts.
struct Fonts<'a> {
    lettering: &'a Lettering,
}

impl Fonts<'_> {
    fn width(&self, face: Typeface, text: &str, size: f32) -> f32 {
        self.lettering.em_width(face, text) * size
    }

    fn cap(&self, face: Typeface, size: f32) -> f32 {
        self.lettering.em_cap(face) * size
    }
}

fn label(row: Row) -> &'static str {
    match row {
        Row::Start => "Start game",
        Row::Level => "Start level:",
        Row::Config => "Config",
        Row::Exit => "Exit",
        Row::Window => "Window:",
        Row::Look => "Look:",
        Row::Effects => "Effects:",
        Row::EffectsVolume => "Effects volume",
        Row::Music => "Music:",
        Row::MusicVolume => "Music volume",
        Row::ResetScore => "Reset high score",
        Row::Back => "Back",
        Row::Yes => "Yes",
        Row::No => "No",
    }
}

/// The words a row can show on the right, all of them (so the column is as
/// wide as the widest, whatever is set).
fn options(row: Row) -> &'static [&'static str] {
    match row {
        Row::Level => &LEVELS,
        Row::Window => &["Windowed", "Full screen"],
        Row::Look => &["Modern", "Classic"],
        Row::Effects | Row::Music => &["On", "Off"],
        _ => &[],
    }
}

fn setting(menu: &Menu, row: Row) -> &'static str {
    let s = &menu.settings;
    let pick = |second: bool| usize::from(second);
    match row {
        Row::Level => LEVELS[menu.level()],
        Row::Window => options(row)[pick(s.fullscreen)],
        Row::Look => options(row)[pick(!s.modern)],
        Row::Effects => options(row)[pick(!s.effects_on)],
        Row::Music => options(row)[pick(!s.music_on)],
        _ => "",
    }
}

/// What a screen's footer says.
fn hints(screen: Screen) -> &'static [(Keycap, &'static str)] {
    match screen {
        Screen::Main => &[
            (Keycap::UpDown, "Move"),
            (Keycap::LeftRight, "Change"),
            (Keycap::Word("ENTER"), "Select"),
        ],
        Screen::Config => &[
            (Keycap::UpDown, "Move"),
            (Keycap::LeftRight, "Adjust"),
            (Keycap::Word("ENTER"), "Select"),
            (Keycap::Word("ESC"), "Back"),
        ],
        Screen::ConfirmReset => &[
            (Keycap::UpDown, "Move"),
            (Keycap::Word("ENTER"), "Select"),
            (Keycap::Word("ESC"), "Back"),
        ],
    }
}

fn heading(screen: Screen) -> Option<&'static str> {
    match screen {
        Screen::Main => None,
        Screen::Config => Some("CONFIG"),
        Screen::ConfirmReset => Some("RESET?"),
    }
}

/// A line under the picked row.
fn note(row: Row) -> Option<&'static str> {
    (row == Row::Start).then_some("Enter starts at the chosen level")
}

/// What a screen's body is made of, top to bottom.
enum Block {
    Row(Row),
    Section(Section),
    Gap(f32),
    Line(&'static str, f32, [u8; 3]),
}

fn blocks(screen: Screen) -> Vec<Block> {
    use Block::{Gap, Line, Row as R, Section as S};
    match screen {
        Screen::Main => vec![
            R(Row::Start),
            Gap(SMALL_GAP),
            R(Row::Level),
            Gap(SMALL_GAP),
            R(Row::Config),
            Gap(SMALL_GAP),
            R(Row::Exit),
        ],
        Screen::Config => vec![
            S(Section::Display),
            R(Row::Window),
            R(Row::Look),
            Gap(SMALL_GAP),
            S(Section::Sound),
            R(Row::Effects),
            R(Row::EffectsVolume),
            R(Row::Music),
            R(Row::MusicVolume),
            Gap(SMALL_GAP),
            S(Section::Misc),
            R(Row::ResetScore),
            R(Row::Back),
        ],
        Screen::ConfirmReset => vec![
            Line("Forget the high score?", 1.0, CREAM),
            Line("This cannot be undone.", NOTE_SIZE, DIM),
            Gap(GAP),
            R(Row::Yes),
            R(Row::No),
        ],
    }
}

fn rgb(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// The width of a slider's bar, and its number's.
fn bar_width() -> f32 {
    (VOLUME_STEPS as f32 - 1.0) * BAR_PITCH + BAR_SEGMENT.0
}

fn layout(menu: &Menu, screen: Screen, fonts: &Fonts) -> Layout {
    let body = blocks(screen);
    let label_face = Typeface::Label;
    let width_of = |text: &str, size: f32| fonts.width(label_face, text, size);

    // The columns: the labels' widest, and the widest thing set against them.
    let rows: Vec<Row> = body
        .iter()
        .filter_map(|b| {
            if let Block::Row(r) = b {
                Some(*r)
            } else {
                None
            }
        })
        .collect();
    let label_w = rows
        .iter()
        .filter(|r| !options(**r).is_empty() || r.is_slider())
        .map(|r| width_of(label(*r), 1.0))
        .fold(0.0, f32::max);
    let value_w = rows
        .iter()
        .map(|&r| {
            if r.is_slider() {
                bar_width() + SMALL_GAP + width_of("10", 0.85)
            } else {
                options(r)
                    .iter()
                    .map(|o| width_of(o, 1.0) + 2.0 * (ARROW_CELL + ARROW_GAP))
                    .fold(0.0, f32::max)
            }
        })
        .fold(0.0, f32::max);
    let valued = value_w > 0.0;
    let widest_label = rows
        .iter()
        .map(|r| width_of(label(*r), 1.0))
        .fold(0.0, f32::max);
    let table = if valued {
        CURSOR + label_w + GAP + value_w
    } else {
        CURSOR + widest_label
    };

    // The footer's width.
    let cap_w = |k: Keycap| match k {
        Keycap::UpDown | Keycap::LeftRight => 2.0 * ARROW_CELL + 0.3,
        Keycap::Word(w) => width_of(w, HINT_SIZE) + 0.9,
    };
    let footer_w: f32 = hints(screen)
        .iter()
        .map(|(k, t)| cap_w(*k) + KEY_GAP + width_of(t, HINT_SIZE))
        .sum::<f32>()
        + HINT_GAP * (hints(screen).len() as f32 - 1.0);
    let lines_w = body
        .iter()
        .filter_map(|b| match b {
            Block::Line(t, size, _) => Some(width_of(t, *size)),
            _ => None,
        })
        .fold(0.0, f32::max);
    let heading_w =
        heading(screen).map_or(0.0, |h| fonts.width(Typeface::Festive, h, HEADING_SIZE));
    let width = 2.0 * PAD_X + table.max(footer_w).max(lines_w).max(heading_w * 0.8);

    let mut out = Layout {
        width,
        height: 0.0,
        shapes: String::new(),
        words: Vec::new(),
        rows: Vec::new(),
        sliders: Vec::new(),
    };
    let cap = fonts.cap(label_face, 1.0);
    let mut y = PAD_Y;

    if let Some(h) = heading(screen) {
        let cap = fonts.cap(Typeface::Festive, HEADING_SIZE);
        let w = fonts.width(Typeface::Festive, h, HEADING_SIZE);
        out.words.push(Words {
            text: h.into(),
            at: ((width - w) / 2.0, y + cap),
            size: HEADING_SIZE,
            face: Typeface::Festive,
            colour: GOLD,
        });
        y += cap + HEADING_GAP;
    }

    // Where the labels start, and the values' column.
    let label_x = |text: &str| match screen {
        Screen::ConfirmReset => (width - width_of(text, 1.0)) / 2.0,
        _ => PAD_X + CURSOR,
    };
    let value_x = PAD_X + CURSOR + label_w + GAP;

    for block in &body {
        match block {
            Block::Gap(g) => y += g,
            Block::Line(text, size, colour) => {
                let w = width_of(text, *size);
                out.words.push(Words {
                    text: (*text).into(),
                    at: (
                        (width - w) / 2.0,
                        y + 0.5 * (ROW + fonts.cap(label_face, *size)),
                    ),
                    size: *size,
                    face: label_face,
                    colour: *colour,
                });
                y += ROW;
            }
            Block::Section(s) => {
                let base = y + SECTION - 0.45;
                out.words.push(Words {
                    text: s.title().to_uppercase(),
                    at: (PAD_X, base),
                    size: SECTION_SIZE,
                    face: label_face,
                    colour: CYAN,
                });
                out.shapes.push_str(&format!(
                    r#"<line x1="{x0}" y1="{yy}" x2="{x1}" y2="{yy}" stroke="{c}" stroke-width="0.06" stroke-dasharray="0.08 0.16" opacity="0.7"/>"#,
                    x0 = PAD_X,
                    x1 = width - PAD_X,
                    yy = base + 0.2,
                    c = rgb(CYAN),
                ));
                y += SECTION;
            }
            Block::Row(row) => {
                let row = *row;
                let picked = menu.picked() == row && menu.screen() == screen;
                let base = y + 0.5 * (ROW + cap);
                let lx = label_x(label(row));
                let colour = if picked { YELLOW_RGB } else { CREAM };
                out.words.push(Words {
                    text: label(row).into(),
                    at: (lx, base),
                    size: 1.0,
                    face: label_face,
                    colour,
                });
                out.rows.push((row, [PAD_X, y, width - PAD_X, y + ROW]));
                if picked {
                    // the paw and its chevron
                    let (pw, ph) = (PAW_WIDTH, PAW_WIDTH * PAW_PAGE.1 / PAW_PAGE.0);
                    let paw_x = lx - CURSOR;
                    out.shapes.push_str(&format!(
                        r#"<g transform="translate({} {}) scale({})">{}</g>"#,
                        paw_x,
                        y + (ROW - ph) / 2.0,
                        pw / PAW_PAGE.0,
                        paw_inner(),
                    ));
                    out.shapes.push_str(&arrow(
                        Arrow::Right,
                        (paw_x + pw + 0.3 + ARROW_CELL / 2.0, y + ROW / 2.0),
                        true,
                    ));
                }
                if let Some(n) = note(row).filter(|_| picked) {
                    out.words.push(Words {
                        text: n.into(),
                        at: (lx, y + ROW + 0.25),
                        size: NOTE_SIZE,
                        face: label_face,
                        colour: DIM,
                    });
                }
                if row.is_slider() {
                    let volume = if row == Row::EffectsVolume {
                        menu.settings.effects_volume
                    } else {
                        menu.settings.music_volume
                    };
                    let live = if row == Row::EffectsVolume {
                        menu.settings.effects_on
                    } else {
                        menu.settings.music_on
                    };
                    let lit = match (live, picked) {
                        (false, _) => "#6b5a2e",
                        (true, true) => AMBER,
                        (true, false) => "#b9a36a",
                    };
                    let (sw, sh) = BAR_SEGMENT;
                    for i in 0..VOLUME_STEPS {
                        let on = i < volume;
                        out.shapes.push_str(&format!(
                            r#"<rect x="{}" y="{}" width="{sw}" height="{sh}" fill="{}"/>"#,
                            value_x + f32::from(i) * BAR_PITCH,
                            y + (ROW - sh) / 2.0,
                            if on { lit } else { OFF },
                        ));
                    }
                    out.sliders
                        .push((row, [value_x, value_x + bar_width(), y, y + ROW]));
                    out.words.push(Words {
                        text: volume.to_string(),
                        at: (
                            value_x + bar_width() + SMALL_GAP,
                            y + 0.5 * (ROW + fonts.cap(label_face, 0.85)),
                        ),
                        size: 0.85,
                        face: label_face,
                        colour: if picked { YELLOW_RGB } else { CREAM },
                    });
                } else if !options(row).is_empty() {
                    let text = setting(menu, row);
                    let column = value_w;
                    let centre = value_x + column / 2.0;
                    let w = width_of(text, 1.0);
                    out.words.push(Words {
                        text: text.into(),
                        at: (centre - w / 2.0, base),
                        size: 1.0,
                        face: label_face,
                        colour,
                    });
                    let half = column / 2.0;
                    let mid = y + ROW / 2.0;
                    out.shapes.push_str(&arrow(
                        Arrow::Left,
                        (centre - half + ARROW_CELL / 2.0, mid),
                        picked,
                    ));
                    out.shapes.push_str(&arrow(
                        Arrow::Right,
                        (centre + half - ARROW_CELL / 2.0, mid),
                        picked,
                    ));
                }
                y += ROW;
                // the note's line is room kept under the row it is for
                if note(row).is_some() {
                    y += 0.8;
                }
            }
        }
    }

    // The footer.
    y += 0.7;
    out.shapes.push_str(&format!(
        r#"<rect x="{PAD_X}" y="{y}" width="{}" height="{FOOTER_RULE}" fill="{RULE}"/>"#,
        width - 2.0 * PAD_X,
    ));
    y += FOOTER_RULE + 0.55;
    let hint_cap = fonts.cap(label_face, HINT_SIZE);
    let mut x = (width - footer_w) / 2.0;
    for (key, text) in hints(screen) {
        let kw = cap_w(*key);
        out.shapes.push_str(&format!(
            r#"<rect x="{x}" y="{y}" width="{kw}" height="{KEY_HEIGHT}" rx="0.2" fill="none" stroke="{AMBER}" stroke-width="0.07"/>"#,
        ));
        let (mx, my) = (x + kw / 2.0, y + KEY_HEIGHT / 2.0);
        match key {
            Keycap::UpDown | Keycap::LeftRight => {
                let (first, second) = if matches!(key, Keycap::UpDown) {
                    (Arrow::Up, Arrow::Down)
                } else {
                    (Arrow::Left, Arrow::Right)
                };
                out.shapes
                    .push_str(&arrow(first, (mx - ARROW_CELL / 2.0, my), true));
                out.shapes
                    .push_str(&arrow(second, (mx + ARROW_CELL / 2.0, my), true));
            }
            Keycap::Word(w) => out.words.push(Words {
                text: (*w).into(),
                at: (mx - width_of(w, HINT_SIZE) / 2.0, my + hint_cap / 2.0),
                size: HINT_SIZE,
                face: label_face,
                colour: GOLD,
            }),
        }
        x += kw + KEY_GAP;
        out.words.push(Words {
            text: (*text).into(),
            at: (x, my + hint_cap / 2.0),
            size: HINT_SIZE,
            face: label_face,
            colour: DIM,
        });
        x += width_of(text, HINT_SIZE) + HINT_GAP;
    }
    y += KEY_HEIGHT;

    out.height = y + PAD_Y;
    out
}

/// The picture of `arrow` (without its page), as its own square at the
/// origin.
fn arrow_inner(arrow: Arrow) -> String {
    let n = arrow as usize;
    // each picture's shapes follow a comment naming it
    let parts: Vec<&str> = ARROWS.split("<!--").skip(1).collect();
    let part = parts.get(n).copied().unwrap_or("");
    let body = part.split_once("-->").map_or("", |(_, b)| b);
    let body = body.split("</svg>").next().unwrap_or("");
    format!(
        r#"<g transform="translate({} 0)">{body}</g>"#,
        -(n as f32) * ARROW_PAGE
    )
}

/// `arrow` drawn in the square of `ARROW_CELL` ems with its middle at (`x`,
/// `y`); dimmer when `bright` is false.
fn arrow(arrow: Arrow, (x, y): (f32, f32), bright: bool) -> String {
    format!(
        r#"<g transform="translate({} {}) scale({})" opacity="{}">{}</g>"#,
        x - ARROW_CELL / 2.0,
        y - ARROW_CELL / 2.0,
        ARROW_CELL / ARROW_PAGE,
        if bright { 1.0 } else { DIM_ARROW },
        arrow_inner(arrow),
    )
}

/// The paw's drawing, without its page.
fn paw_inner() -> &'static str {
    let start = PAW.find('>').map_or(0, |i| i + 1);
    let end = PAW.rfind("</svg>").unwrap_or(PAW.len());
    &PAW[start..end]
}

/// A shape of an ear: its colour, and its points as steps from the corner of
/// the frame, in the design's units.
type Part = (&'static str, &'static [(f32, f32)]);

/// The outline, the body, the lit edge and the pink inside, back to front.
const LEFT_EAR: [Part; 5] = [
    (
        "#050811",
        &[
            (-2.0, 0.0),
            (-2.0, -20.0),
            (2.0, -28.0),
            (8.0, -30.0),
            (14.0, -26.0),
            (22.0, -16.0),
            (30.0, -4.0),
            (32.0, 0.0),
        ],
    ),
    (
        "#f59e0b",
        &[
            (0.0, 0.0),
            (0.0, -18.0),
            (4.0, -26.0),
            (8.0, -28.0),
            (12.0, -24.0),
            (20.0, -14.0),
            (28.0, -2.0),
            (28.0, 0.0),
        ],
    ),
    (
        "#fde047",
        &[
            (2.0, 0.0),
            (2.0, -18.0),
            (6.0, -26.0),
            (8.0, -26.0),
            (4.0, -18.0),
            (4.0, 0.0),
        ],
    ),
    (
        "#f472b6",
        &[
            (6.0, 0.0),
            (6.0, -16.0),
            (9.0, -20.0),
            (14.0, -16.0),
            (20.0, -6.0),
            (22.0, 0.0),
        ],
    ),
    (
        "#fbcfe8",
        &[
            (8.0, 0.0),
            (8.0, -12.0),
            (11.0, -14.0),
            (15.0, -8.0),
            (16.0, 0.0),
        ],
    ),
];

/// The right ear, drawn from the right corner inwards: the same, with a
/// playful nick in its outer edge in place of the lit edge.
const RIGHT_EAR: [Part; 6] = [
    LEFT_EAR[0],
    LEFT_EAR[1],
    (
        "#050811",
        &[(-2.0, -20.0), (2.0, -20.0), (2.0, -16.0), (-2.0, -16.0)],
    ),
    (
        "#d97706",
        &[(2.0, 0.0), (2.0, -14.0), (6.0, -14.0), (6.0, 0.0)],
    ),
    LEFT_EAR[3],
    LEFT_EAR[4],
];

/// The frame round a panel of `w` by `h` ems.
fn frame(w: f32, h: f32) -> String {
    let mut s = String::new();
    let rect = |x: f32, y: f32, w: f32, h: f32, fill: &str| {
        format!(r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{fill}"/>"#)
    };
    s += &rect(
        -RIM_WIDTH,
        -RIM_WIDTH,
        w + 2.0 * RIM_WIDTH,
        h + 2.0 * RIM_WIDTH,
        RIM,
    );
    s += &format!(
        r#"<rect x="0" y="0" width="{w}" height="{h}" fill="{NIGHT}" fill-opacity="{NIGHT_OPACITY}"/>"#
    );
    s += &rect(0.0, 0.0, w, BORDER, AMBER);
    s += &rect(0.0, h - BORDER, w, BORDER, AMBER);
    s += &rect(0.0, 0.0, BORDER, h, AMBER);
    s += &rect(w - BORDER, 0.0, BORDER, h, AMBER);
    s += &rect(
        RIM_WIDTH,
        RIM_WIDTH,
        w - 2.0 * RIM_WIDTH,
        INNER_WIDTH,
        YELLOW,
    );
    s += &rect(
        RIM_WIDTH,
        h - BORDER,
        w - 2.0 * RIM_WIDTH,
        INNER_WIDTH,
        AMBER_DARK,
    );
    s += &format!(
        r#"<rect x="{i}" y="{i}" width="{}" height="{}" fill="none" stroke="{LINE}" stroke-width="{INNER_WIDTH}"/>"#,
        w - 2.0 * INNER_INSET,
        h - 2.0 * INNER_INSET,
        i = INNER_INSET,
    );
    // The top corners: a cat's ear on each.
    for (parts, mirrored) in [(&LEFT_EAR[..], false), (&RIGHT_EAR[..], true)] {
        for (colour, points) in parts {
            let at: Vec<String> = points
                .iter()
                .map(|&(dx, dy)| {
                    let (x, dx) = if mirrored { (w, -dx) } else { (0.0, dx) };
                    format!("{},{}", x + dx * U, dy * U)
                })
                .collect();
            s += &format!(r#"<polygon points="{}" fill="{colour}"/>"#, at.join(" "));
        }
    }
    // The bottom corners.
    for (x, dir) in [(0.0, 1.0), (w, -1.0)] {
        s += &format!(
            r#"<polygon points="{},{} {},{} {},{}" fill="{YELLOW}"/>"#,
            x,
            h - FOOT,
            x + dir * FOOT,
            h,
            x,
            h,
        );
    }
    s
}

/// What the panel stands over its margin: above (the horns) and at the sides
/// (the rim), in ems.
const OVER: (f32, f32) = (RIM_WIDTH, EARS);

fn page(layout: &Layout) -> String {
    let (w, h) = (layout.width, layout.height);
    let (side, top) = OVER;
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{} {} {} {}" width="{}" height="{}">{}{}</svg>"#,
        -side,
        -top,
        w + 2.0 * side,
        h + top + side,
        w + 2.0 * side,
        h + top + side,
        frame(w, h),
        layout.shapes,
    )
}

/// The key a drawn panel is kept under.
type Look = (Screen, Row, u64, u64);

pub struct MenuPanel {
    lettering: Lettering,
    drawn: Option<(Look, Pixmap)>,
}

impl Default for MenuPanel {
    fn default() -> Self {
        Self::new()
    }
}

/// Where a panel is, on the screen: for the pointer.
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    /// The panel's top left, in canvas pixels, and the em in pixels.
    pub origin: (f32, f32),
    pub em: f32,
}

impl MenuPanel {
    pub fn new() -> Self {
        Self {
            lettering: Lettering::new(),
            drawn: None,
        }
    }

    fn fonts(&self) -> Fonts<'_> {
        Fonts {
            lettering: &self.lettering,
        }
    }

    /// The layout of the menu's present screen.
    pub fn layout(&self, menu: &Menu) -> Layout {
        layout(menu, menu.screen(), &self.fonts())
    }

    /// The size of the biggest panel, in ems: the widest and the tallest of
    /// the screens.
    fn biggest(&self, menu: &Menu) -> (f32, f32) {
        let fonts = self.fonts();
        [Screen::Main, Screen::Config, Screen::ConfirmReset]
            .into_iter()
            .map(|s| layout(menu, s, &fonts))
            .fold((1.0, 1.0), |(w, h), l| (w.max(l.width), h.max(l.height)))
    }

    /// The em in screen pixels, and where the panels' top is: under the logo
    /// as far as the room under it allows, the em never less than
    /// `LEAST_EM_PX`; when that leaves the panel too tall for the room, it
    /// covers the logo and tagline too, standing on the bottom margin.
    fn fit(&self, menu: &Menu, view: &View) -> (f32, f32) {
        let (wide, tall) = self.biggest(menu);
        let edge = BOTTOM_MARGIN * view.scale;
        let logo_bottom = view.y(super::title::LOGO_BOTTOM);
        let under = (view.y(HEIGHT as f32) - logo_bottom - edge) / (UNDER_LOGO + OVER.1 + tall);
        let wanted = under.min(BIGGEST_EM * view.scale).max(LEAST_EM_PX);
        // but the window has to hold it
        let by_height = (view.height as f32 - 2.0 * edge) / (OVER.1 + tall + OVER.0);
        let by_width = (view.width as f32 - 2.0 * edge) / (wide + 2.0 * OVER.0);
        let em = wanted.min(by_height).min(by_width);
        let preferred = logo_bottom + (UNDER_LOGO + OVER.1) * em;
        let lowest = view.height as f32 - edge - tall * em;
        (em, preferred.min(lowest).max(edge + OVER.1 * em))
    }

    /// Draw the menu's present screen over `out` (the canvas of `view`),
    /// centred across the window. Where it ended up.
    pub fn draw(&mut self, out: &mut [u8], view: &View, menu: &Menu) -> (Placement, Layout) {
        let (em, top) = self.fit(menu, view);
        let layout = self.layout(menu);
        let origin = (
            (view.width as f32 / 2.0 - layout.width * em / 2.0).round(),
            top.round(),
        );

        let s = menu.settings;
        let look: Look = (
            menu.screen(),
            menu.picked(),
            u64::from(em.to_bits()) | u64::from(menu.level() as u32) << 32,
            u64::from(s.fullscreen)
                | u64::from(s.modern) << 1
                | u64::from(s.effects_on) << 2
                | u64::from(s.music_on) << 3
                | u64::from(s.effects_volume) << 8
                | u64::from(s.music_volume) << 16,
        );
        if self.drawn.as_ref().is_none_or(|(l, _)| *l != look) {
            let svg = page(&layout);
            let pixmap = Art::parse(&svg, &usvg::Options::default())
                .ok()
                .and_then(|art| super::rasterise(&art, em, false));
            self.drawn = pixmap.map(|p| (look, p));
        }
        if let Some((_, pixmap)) = &self.drawn {
            super::blend(
                out,
                view.width,
                pixmap,
                (origin.0 - OVER.0 * em).round() as i32,
                (origin.1 - OVER.1 * em).round() as i32,
            );
        }

        // The words, over it.
        for w in &layout.words {
            let px = w.size * em;
            let at = (origin.0 + w.at.0 * em, origin.1 + w.at.1 * em);
            if w.face == Typeface::Festive {
                // a heading: a shadow and an edge, then the letters
                let edge = (em * 0.07).round().max(1.0) as u32;
                let drop = (em * 0.09).round().max(1.0);
                self.lettering.set(
                    out,
                    view.width,
                    &w.text,
                    (at.0 + drop, at.1 + drop),
                    (px, edge, w.face),
                    HEADING_SHADOW,
                );
                self.lettering.set(
                    out,
                    view.width,
                    &w.text,
                    at,
                    (px, edge, w.face),
                    HEADING_EDGE,
                );
            }
            self.lettering
                .set(out, view.width, &w.text, at, (px, 0, w.face), w.colour);
        }
        (Placement { origin, em }, layout)
    }
}

impl Placement {
    /// The row, and how far along its slider if it is on one, at (`x`, `y`)
    /// on the canvas, in a panel laid out as `layout`.
    pub fn at(&self, layout: &Layout, x: f32, y: f32) -> Option<(Row, Option<f32>)> {
        let (px, py) = ((x - self.origin.0) / self.em, (y - self.origin.1) / self.em);
        let slider = layout.slider_at(px, py);
        let row = slider
            .map(|(row, _)| row)
            .or_else(|| layout.row_at(px, py))?;
        Some((row, slider.map(|(_, at)| at)))
    }
}

impl Layout {
    /// The row at (`x`, `y`) in ems from the panel's top left.
    pub fn row_at(&self, x: f32, y: f32) -> Option<Row> {
        self.rows
            .iter()
            .find(|(_, r)| x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3])
            .map(|(row, _)| *row)
    }

    /// How far along its track a slider is at `x`, if (`x`, `y`) is on a
    /// slider's row.
    pub fn slider_at(&self, x: f32, y: f32) -> Option<(Row, f32)> {
        self.sliders
            .iter()
            .find(|(_, r)| y >= r[2] && y <= r[3] && x >= r[0] - 0.5 && x <= r[1] + 0.5)
            .map(|(row, r)| (*row, ((x - r[0]) / (r[1] - r[0])).clamp(0.0, 1.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::{Input, Settings};

    fn menu() -> Menu {
        Menu::new(
            0,
            Settings {
                fullscreen: false,
                modern: true,
                effects_on: true,
                effects_volume: 10,
                music_on: true,
                music_volume: 5,
            },
        )
    }

    #[test]
    fn a_panel_is_as_big_as_its_rows_need() {
        let panel = MenuPanel::new();
        let m = menu();
        let fonts = panel.fonts();
        let main = layout(&m, Screen::Main, &fonts);
        let config = layout(&m, Screen::Config, &fonts);
        let confirm = layout(&m, Screen::ConfirmReset, &fonts);
        // the settings have the most rows
        assert!(config.height > main.height && config.height > confirm.height);
        // every row has a place inside its panel
        for l in [&main, &config, &confirm] {
            assert!(!l.rows.is_empty());
            for (_, r) in &l.rows {
                assert!(r[0] >= 0.0 && r[2] <= l.width && r[3] <= l.height, "{r:?}");
            }
        }
        assert_eq!(config.rows.len(), 8);
        assert_eq!(config.sliders.len(), 2);
    }

    #[test]
    fn a_row_is_found_under_the_pointer() {
        let panel = MenuPanel::new();
        let l = panel.layout(&menu());
        for (row, r) in &l.rows {
            assert_eq!(
                l.row_at((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0),
                Some(*row)
            );
        }
        assert_eq!(l.row_at(-1.0, 0.0), None);
    }

    #[test]
    fn a_slider_is_read_along_its_track() {
        let mut m = menu();
        m.input(Input::Click(Row::Config));
        let panel = MenuPanel::new();
        let l = panel.layout(&m);
        let (row, [x0, x1, y0, y1]) = l.sliders[0];
        assert_eq!(row, Row::EffectsVolume);
        let (_, at) = l.slider_at((x0 + x1) / 2.0, (y0 + y1) / 2.0).unwrap();
        assert!((at - 0.5).abs() < 0.01);
        assert_eq!(l.slider_at(x1 + 2.0, (y0 + y1) / 2.0), None);
    }

    #[test]
    fn every_page_parses() {
        let panel = MenuPanel::new();
        let mut m = menu();
        for _ in 0..3 {
            let svg = page(&panel.layout(&m));
            assert!(Art::parse(&svg, &usvg::Options::default()).is_ok(), "{svg}");
            m.input(Input::Click(Row::Config));
            m.input(Input::Click(Row::ResetScore));
        }
    }
}
