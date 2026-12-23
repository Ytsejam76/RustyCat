//! The modern look's start menu and its settings, as plain logic: what the
//! rows are, which is picked, and what each key, click or drag does. It draws
//! nothing and touches no window or sound; it says what to do with an
//! [`Action`], and whoever drives it (the title screen) does it.
//!
//! The menu is a start menu (start the game, choose the level, open the
//! settings, quit) and a settings screen (display, sound, misc).

/// The game's skill levels, easiest first.
pub const LEVELS: [&str; 4] = ["Kitten", "House cat", "Tough cat", "Alley cat"];

/// A volume is set in this many steps (0 is silence).
pub const VOLUME_STEPS: u8 = 10;

/// The screens of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Main,
    Config,
    /// "Reset the high score?"
    ConfirmReset,
}

/// A row of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    // Main
    Start,
    Level,
    Config,
    Exit,
    // Config
    Window,
    Look,
    Effects,
    EffectsVolume,
    Music,
    MusicVolume,
    ResetScore,
    Back,
    // Confirm
    Yes,
    No,
}

/// What the settings screen groups its rows under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Display,
    Sound,
    Misc,
}

impl Section {
    pub fn title(self) -> &'static str {
        match self {
            Section::Display => "Display",
            Section::Sound => "Sound",
            Section::Misc => "Misc",
        }
    }
}

impl Row {
    /// The group a row of the settings screen is under.
    pub fn section(self) -> Option<Section> {
        match self {
            Row::Window | Row::Look => Some(Section::Display),
            Row::Effects | Row::EffectsVolume | Row::Music | Row::MusicVolume => {
                Some(Section::Sound)
            }
            Row::ResetScore => Some(Section::Misc),
            _ => None,
        }
    }

    /// Whether the row is a volume slider.
    pub fn is_slider(self) -> bool {
        matches!(self, Row::EffectsVolume | Row::MusicVolume)
    }
}

/// What the player has chosen for the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub fullscreen: bool,
    pub modern: bool,
    pub effects_on: bool,
    pub effects_volume: u8,
    pub music_on: bool,
    pub music_volume: u8,
}

impl Settings {
    /// The volume as a factor, from 0 to 1 (0 when it is switched off).
    pub fn effects_gain(&self) -> f32 {
        gain(self.effects_on, self.effects_volume)
    }

    pub fn music_gain(&self) -> f32 {
        gain(self.music_on, self.music_volume)
    }
}

fn gain(on: bool, volume: u8) -> f32 {
    if on {
        f32::from(volume.min(VOLUME_STEPS)) / f32::from(VOLUME_STEPS)
    } else {
        0.0
    }
}

/// A setting that changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Fullscreen(bool),
    Modern(bool),
    Effects { on: bool, volume: u8 },
    Music { on: bool, volume: u8 },
}

/// What the menu asks of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Start a game at this level (an index into [`LEVELS`]).
    Start(usize),
    /// The level shown changed.
    Level(usize),
    /// A setting changed: apply it now.
    Changed(Change),
    /// The settings screen was left: save them.
    Save,
    /// Forget the high score.
    ResetHighScore,
    Quit,
}

/// What the player did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    Up,
    Down,
    Left,
    Right,
    Enter,
    /// Esc.
    Back,
    /// The pointer is over a row.
    Hover(Row),
    /// A row was clicked.
    Click(Row),
    /// A slider was pressed or dragged: `at` is how far along it, 0 to 1.
    Drag(Row, f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    screen: Screen,
    picked: Row,
    level: usize,
    pub settings: Settings,
}

impl Menu {
    pub fn new(level: usize, settings: Settings) -> Self {
        Self {
            screen: Screen::Main,
            picked: Row::Start,
            level: level.min(LEVELS.len() - 1),
            settings,
        }
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    pub fn picked(&self) -> Row {
        self.picked
    }

    pub fn level(&self) -> usize {
        self.level
    }

    /// The rows of the screen, top to bottom.
    pub fn rows(&self) -> &'static [Row] {
        match self.screen {
            Screen::Main => &[Row::Start, Row::Level, Row::Config, Row::Exit],
            Screen::Config => &[
                Row::Window,
                Row::Look,
                Row::Effects,
                Row::EffectsVolume,
                Row::Music,
                Row::MusicVolume,
                Row::ResetScore,
                Row::Back,
            ],
            Screen::ConfirmReset => &[Row::Yes, Row::No],
        }
    }

    /// Go to `screen`, picking its `row`.
    fn go(&mut self, screen: Screen, row: Row) {
        self.screen = screen;
        self.picked = row;
    }

    fn step_pick(&mut self, by: isize) {
        let rows = self.rows();
        let at = rows.iter().position(|&r| r == self.picked).unwrap_or(0) as isize;
        self.picked = rows[(at + by).rem_euclid(rows.len() as isize) as usize];
    }

    /// Do what the player did; what is to be done about it, if anything.
    pub fn input(&mut self, input: Input) -> Option<Action> {
        match input {
            Input::Up => self.step_pick(-1),
            Input::Down => self.step_pick(1),
            Input::Left => return self.change(self.picked, -1),
            Input::Right => return self.change(self.picked, 1),
            Input::Enter => return self.activate(self.picked),
            Input::Back => return self.back(),
            Input::Hover(row) => {
                if self.rows().contains(&row) {
                    self.picked = row;
                }
            }
            Input::Click(row) => {
                if self.rows().contains(&row) {
                    self.picked = row;
                    return self.activate(row);
                }
            }
            Input::Drag(row, at) => {
                if self.rows().contains(&row) && row.is_slider() {
                    self.picked = row;
                    let volume = (at.clamp(0.0, 1.0) * f32::from(VOLUME_STEPS)).round() as u8;
                    return self.set_volume(row, volume);
                }
            }
        }
        None
    }

    fn back(&mut self) -> Option<Action> {
        match self.screen {
            Screen::Main => None,
            Screen::Config => {
                self.go(Screen::Main, Row::Config);
                Some(Action::Save)
            }
            Screen::ConfirmReset => {
                self.go(Screen::Config, Row::ResetScore);
                None
            }
        }
    }

    /// Enter, or a click, on `row`.
    fn activate(&mut self, row: Row) -> Option<Action> {
        match row {
            Row::Start => Some(Action::Start(self.level)),
            Row::Level => self.change(row, 1),
            Row::Config => {
                self.go(Screen::Config, Row::Window);
                None
            }
            Row::Exit => Some(Action::Quit),
            Row::Window | Row::Look | Row::Effects | Row::Music => self.change(row, 1),
            Row::EffectsVolume | Row::MusicVolume => None,
            Row::ResetScore => {
                // Asked first, and "No" is where it starts.
                self.go(Screen::ConfirmReset, Row::No);
                None
            }
            Row::Back => self.back(),
            Row::Yes => {
                self.go(Screen::Config, Row::ResetScore);
                Some(Action::ResetHighScore)
            }
            Row::No => self.back(),
        }
    }

    /// Left or right (`by` -1 or 1) on `row`: flip a switch, step a value.
    fn change(&mut self, row: Row, by: i8) -> Option<Action> {
        let s = &mut self.settings;
        match row {
            Row::Level => {
                self.level = (self.level as isize + isize::from(by))
                    .rem_euclid(LEVELS.len() as isize) as usize;
                Some(Action::Level(self.level))
            }
            Row::Window => {
                s.fullscreen = !s.fullscreen;
                Some(Action::Changed(Change::Fullscreen(s.fullscreen)))
            }
            Row::Look => {
                s.modern = !s.modern;
                Some(Action::Changed(Change::Modern(s.modern)))
            }
            Row::Effects => {
                s.effects_on = !s.effects_on;
                Some(self.sound_changed(Row::Effects))
            }
            Row::Music => {
                s.music_on = !s.music_on;
                Some(self.sound_changed(Row::Music))
            }
            Row::EffectsVolume => {
                let volume = step(s.effects_volume, by);
                self.set_volume(row, volume)
            }
            Row::MusicVolume => {
                let volume = step(s.music_volume, by);
                self.set_volume(row, volume)
            }
            _ => None,
        }
    }

    fn set_volume(&mut self, row: Row, volume: u8) -> Option<Action> {
        let s = &mut self.settings;
        let slot = if row == Row::EffectsVolume {
            &mut s.effects_volume
        } else {
            &mut s.music_volume
        };
        if *slot == volume {
            return None;
        }
        *slot = volume;
        Some(self.sound_changed(row))
    }

    fn sound_changed(&self, row: Row) -> Action {
        let s = &self.settings;
        Action::Changed(match row {
            Row::Effects | Row::EffectsVolume => Change::Effects {
                on: s.effects_on,
                volume: s.effects_volume,
            },
            _ => Change::Music {
                on: s.music_on,
                volume: s.music_volume,
            },
        })
    }
}

/// `volume` one step down (`by` -1) or up, held between silence and full.
fn step(volume: u8, by: i8) -> u8 {
    volume.saturating_add_signed(by).min(VOLUME_STEPS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings {
            fullscreen: false,
            modern: true,
            effects_on: true,
            effects_volume: 10,
            music_on: true,
            music_volume: 5,
        }
    }

    fn menu() -> Menu {
        Menu::new(1, settings())
    }

    /// Press `inputs` in turn; the actions they asked for.
    fn press(menu: &mut Menu, inputs: &[Input]) -> Vec<Action> {
        inputs.iter().filter_map(|&i| menu.input(i)).collect()
    }

    #[test]
    fn it_starts_on_start_at_the_level_given() {
        let mut m = menu();
        assert_eq!(
            (m.screen(), m.picked(), m.level()),
            (Screen::Main, Row::Start, 1)
        );
        assert_eq!(m.input(Input::Enter), Some(Action::Start(1)));
    }

    #[test]
    fn up_and_down_go_round_the_rows() {
        let mut m = menu();
        press(&mut m, &[Input::Up]);
        assert_eq!(m.picked(), Row::Exit);
        press(&mut m, &[Input::Down]);
        assert_eq!(m.picked(), Row::Start);
        press(&mut m, &[Input::Down, Input::Down]);
        assert_eq!(m.picked(), Row::Config);
    }

    #[test]
    fn the_level_goes_round_both_ways() {
        let mut m = menu();
        press(&mut m, &[Input::Down]);
        let seen = press(
            &mut m,
            &[Input::Right, Input::Right, Input::Right, Input::Right],
        );
        assert_eq!(
            seen,
            [
                Action::Level(2),
                Action::Level(3),
                Action::Level(0),
                Action::Level(1)
            ]
        );
        assert_eq!(press(&mut m, &[Input::Left]), [Action::Level(0)]);
        assert_eq!(press(&mut m, &[Input::Left]), [Action::Level(3)]);
        // Enter moves on too
        assert_eq!(press(&mut m, &[Input::Enter]), [Action::Level(0)]);
        // and Start starts there
        press(&mut m, &[Input::Up]);
        assert_eq!(m.input(Input::Enter), Some(Action::Start(0)));
    }

    #[test]
    fn a_level_out_of_range_is_held_to_the_last() {
        assert_eq!(Menu::new(9, settings()).level(), LEVELS.len() - 1);
    }

    #[test]
    fn exit_quits() {
        let mut m = menu();
        press(&mut m, &[Input::Up]);
        assert_eq!(m.input(Input::Enter), Some(Action::Quit));
    }

    #[test]
    fn esc_on_the_main_screen_does_nothing() {
        assert_eq!(menu().input(Input::Back), None);
    }

    fn in_config() -> Menu {
        let mut m = menu();
        press(&mut m, &[Input::Down, Input::Down, Input::Enter]);
        assert_eq!((m.screen(), m.picked()), (Screen::Config, Row::Window));
        m
    }

    #[test]
    fn leaving_the_settings_saves_them_and_lands_on_config() {
        let mut m = in_config();
        assert_eq!(m.input(Input::Back), Some(Action::Save));
        assert_eq!((m.screen(), m.picked()), (Screen::Main, Row::Config));
        // the Back row does the same
        let mut m = in_config();
        press(&mut m, &[Input::Up]);
        assert_eq!(m.picked(), Row::Back);
        assert_eq!(m.input(Input::Enter), Some(Action::Save));
    }

    #[test]
    fn the_switches_flip_with_enter_left_and_right() {
        let mut m = in_config();
        assert_eq!(
            press(&mut m, &[Input::Enter, Input::Left, Input::Right]),
            [
                Action::Changed(Change::Fullscreen(true)),
                Action::Changed(Change::Fullscreen(false)),
                Action::Changed(Change::Fullscreen(true)),
            ]
        );
        press(&mut m, &[Input::Down]);
        assert_eq!(
            m.input(Input::Enter),
            Some(Action::Changed(Change::Modern(false)))
        );
    }

    #[test]
    fn a_volume_steps_and_stops_at_its_ends() {
        let mut m = in_config();
        press(&mut m, &[Input::Down, Input::Down, Input::Down]);
        assert_eq!(m.picked(), Row::EffectsVolume);
        // already full
        assert_eq!(m.input(Input::Right), None);
        assert_eq!(
            m.input(Input::Left),
            Some(Action::Changed(Change::Effects {
                on: true,
                volume: 9
            }))
        );
        for _ in 0..20 {
            m.input(Input::Left);
        }
        assert_eq!(m.settings.effects_volume, 0);
        assert_eq!(m.input(Input::Left), None);
        // Enter on a slider does nothing
        assert_eq!(m.input(Input::Enter), None);
    }

    #[test]
    fn switching_off_keeps_the_volume() {
        let mut m = in_config();
        press(
            &mut m,
            &[Input::Down, Input::Down, Input::Down, Input::Down],
        );
        assert_eq!(m.picked(), Row::Music);
        assert_eq!(
            m.input(Input::Enter),
            Some(Action::Changed(Change::Music {
                on: false,
                volume: 5
            }))
        );
        assert_eq!(m.settings.music_gain(), 0.0);
        m.input(Input::Enter);
        assert_eq!(m.settings.music_gain(), 0.5);
    }

    #[test]
    fn a_slider_dragged_takes_the_step_nearest() {
        let mut m = in_config();
        assert_eq!(
            m.input(Input::Drag(Row::MusicVolume, 0.31)),
            Some(Action::Changed(Change::Music {
                on: true,
                volume: 3
            }))
        );
        assert_eq!(m.picked(), Row::MusicVolume);
        // the same step again says nothing
        assert_eq!(m.input(Input::Drag(Row::MusicVolume, 0.29)), None);
        // past the ends
        m.input(Input::Drag(Row::MusicVolume, 4.0));
        assert_eq!(m.settings.music_volume, VOLUME_STEPS);
        m.input(Input::Drag(Row::MusicVolume, -1.0));
        assert_eq!(m.settings.music_volume, 0);
        // a row that isn't a slider
        assert_eq!(m.input(Input::Drag(Row::Window, 1.0)), None);
    }

    #[test]
    fn resetting_the_high_score_asks_first_and_starts_on_no() {
        let mut m = in_config();
        press(&mut m, &[Input::Up, Input::Up]);
        assert_eq!(m.picked(), Row::ResetScore);
        assert_eq!(m.input(Input::Enter), None);
        assert_eq!((m.screen(), m.picked()), (Screen::ConfirmReset, Row::No));
        // No, and Esc, change nothing
        assert_eq!(m.input(Input::Enter), None);
        assert_eq!((m.screen(), m.picked()), (Screen::Config, Row::ResetScore));
        m.input(Input::Enter);
        assert_eq!(m.input(Input::Back), None);
        assert_eq!(m.screen(), Screen::Config);
        // Yes does
        m.input(Input::Enter);
        m.input(Input::Up);
        assert_eq!(m.picked(), Row::Yes);
        assert_eq!(m.input(Input::Enter), Some(Action::ResetHighScore));
        assert_eq!(m.screen(), Screen::Config);
    }

    #[test]
    fn the_pointer_picks_and_clicks() {
        let mut m = menu();
        assert_eq!(m.input(Input::Hover(Row::Exit)), None);
        assert_eq!(m.picked(), Row::Exit);
        // a row of another screen is ignored
        m.input(Input::Hover(Row::Look));
        assert_eq!(m.picked(), Row::Exit);
        assert_eq!(m.input(Input::Click(Row::Config)), None);
        assert_eq!(m.screen(), Screen::Config);
        assert_eq!(
            m.input(Input::Click(Row::Look)),
            Some(Action::Changed(Change::Modern(false)))
        );
        assert_eq!(m.input(Input::Click(Row::Start)), None);
    }

    #[test]
    fn every_row_of_the_settings_has_its_place() {
        let m = in_config();
        let sections: Vec<_> = m.rows().iter().map(|r| r.section()).collect();
        assert_eq!(
            sections
                .iter()
                .filter(|s| **s == Some(Section::Display))
                .count(),
            2
        );
        assert_eq!(
            sections
                .iter()
                .filter(|s| **s == Some(Section::Sound))
                .count(),
            4
        );
        assert_eq!(
            sections
                .iter()
                .filter(|s| **s == Some(Section::Misc))
                .count(),
            1
        );
        assert_eq!(Section::Sound.title(), "Sound");
    }
}
