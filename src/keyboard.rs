#![allow(unused)]

use log::{debug, info};
use std::sync::{Arc, Condvar, Mutex};
use winit::keyboard::KeyCode;

/// Keyboard state storage that emulates the old memory layout.
///
/// We mirror a 22-byte table (DS:06A1..06B6 in the original),
/// plus a few counters used by the busy-wait logic.
///
/// Bit convention in `key_state`:
/// - 0x00 = key is currently down
/// - 0x80 = key is currently up / not pressed
///
/// We also keep a monotonically increasing `keypress_counter` that bumps
/// whenever a *press* happens. That lets old code do:
/// "wait until a new keypress occurs".
#[derive(Debug, Default)]
struct KeyboardHandlerInner {
    key_state: [u8; 22],
    keypress_counter: u32, // DS:0693
    keypress_snapshot: u32,
    keypress_counter_deadline: u32, // DS:6E00 (timeout/debounce in original code)
    saved_keypress_counter: u32,    // DS:6150 (used in original for some reason)
    room_request: Option<u8>,       // debug: jump to this scene (0 = alley)
    /// What the player did to the start menu, not yet read.
    menu: std::collections::VecDeque<crate::menu::Input>,
}

/// Debug: the "scene" asked of `request_room` for the bonus screen.
pub const BONUS_REQUEST: u8 = 8;

/// Logical keys we track in the 22-byte table.
/// The numeric value of each variant is its index in `key_state`.
///
/// Updated mapping (scan codes shown for reference):
///
/// | Index | Scan  | Meaning                                      |
///
/// |     0 | 0x38  | Alt                                          |
/// |     1 | 0x48  | Up                                           |
/// |     2 | 0x4D  | Right                                        |
/// |     3 | 0x50  | Down                                         |
/// |     4 | 0x4B  | Left                                         |
/// |     5 | 0x49  | Up-Right    (PgUp / Numpad9)                 |
/// |     6 | 0x51  | Down-Right  (PgDn / Numpad3)                 |
/// |     7 | 0x4F  | Down-Left   (End / Numpad1)                  |
/// |     8 | 0x47  | Up-Left     (Home / Numpad7)                 |
/// |     9 | 0x01  | Esc                                          |
/// |    10 | 0x15  | Y (confirm)                                  |
/// |    11 | 0x31  | N (cancel)                                   |
/// |    12 | 0x02  | '1' (difficulty 1)                           |
/// |    13 | 0x03  | '2' (difficulty 2)                           |
/// |    14 | 0x04  | '3' (difficulty 3)                           |
/// |    15 | 0x05  | '4' (difficulty 4)                           |
/// |    16 | 0x1F  | S (sound toggle, used with Ctrl)             |
/// |    17 | 0x32  | M (return to difficulty menu, used with Ctrl)|
/// |    18 | 0x1D  | Ctrl                                         |
/// |    19 | 0x14  | UnusedT ('T' present but not used)           |
/// |    20 | 0x13  | R (restart, used with Ctrl)                  |
/// |    21 | 0x0A  | '9' (cheat: extra lives, used with Ctrl)     |
/// |------:|:-----:|----------------------------------------------|
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyIdx {
    Alt = 0,          // 0
    Up = 1,           // 1
    Right = 2,        // 2
    Down = 3,         // 3
    Left = 4,         // 4
    UpRight = 5,      // 5
    DownRight = 6,    // 6
    DownLeft = 7,     // 7
    UpLeft = 8,       // 8
    Esc = 9,          // 9
    YConfirm = 10,    // 10
    NCancel = 11,     // 11
    Kid = 12,         // 12 (K)
    House = 13,       // 13 (H)
    Tough = 14,       // 14 (T)
    Alley = 15,       // 15 (A)
    SoundToggle = 16, // 16 (S, with Ctrl)
    Restart = 17,     // 17 (R, with Ctrl)
    Ctrl = 18,        // 18
    Delete = 19,      // 19 (for Ctrl+Alt+Delw
    MenuReturn = 20,  // 20 (M, with Ctrl)
    LivesCheat9 = 21, // 21 ('9', with Ctrl)
}

impl KeyIdx {
    #[inline]
    pub const fn as_index(self) -> usize {
        self as u8 as usize
    }
}

/// Convert a `winit::keyboard::KeyCode` to a logical slot in the 22-byte table.
/// Returns None for keys we don't track.
#[inline]
pub fn keycode_to_keyidx(code: KeyCode) -> Option<KeyIdx> {
    use KeyCode::*;
    use KeyIdx::*;

    Some(match code {
        // modifiers
        AltLeft | AltRight => Alt,
        ControlLeft | ControlRight => Ctrl,

        // arrows (also accept numpad directions)
        ArrowUp | Numpad8 => Up,
        ArrowRight | Numpad6 => Right,
        ArrowDown | Numpad2 => Down,
        ArrowLeft | Numpad4 => Left,

        // diagonals: nav cluster and numpad
        PageUp | Numpad9 => UpRight,
        PageDown | Numpad3 => DownRight,
        End | Numpad1 => DownLeft,
        Home | Numpad7 => UpLeft,

        // main
        Escape => Esc,

        // letters used by hotkeys
        KeyY => YConfirm,
        KeyN => NCancel,
        KeyS => SoundToggle,
        KeyM => MenuReturn,
        KeyT => Tough,
        KeyR => Restart,

        KeyK => Kid,   // 12 (K)
        KeyH => House, // 13 (H)
        KeyT => Tough, // 14 (T)
        KeyA => Alley, // 15 (A)
        Digit9 => LivesCheat9,

        _ => return None,
    })
}

/// Convenience: just the table index (usize) instead of KeyIdx.
#[inline]
pub fn keycode_to_index(code: KeyCode) -> Option<usize> {
    keycode_to_keyidx(code).map(|k| k.as_index())
}

/// Encode the byte we store in `key_state[idx]`.
/// The original table used bit7=1 for "released", bit7=0 for "pressed".
#[inline]
pub fn key_state_byte(pressed: bool) -> u8 {
    if pressed { 0x00 } else { 0x80 }
}

impl KeyboardHandlerInner {
    /// Update internal table for a single key event, and bump the keypress counter
    /// if this was a "press".
    fn set_key(&mut self, code: KeyCode, pressed: bool) {
        if pressed {
            // bump latch/counter on press
            self.keypress_counter += 1;
            debug!("Key pressed: {code:?}");
        } else {
            debug!("Key released: {code:?}");
        }

        if let Some(idx) = keycode_to_index(code) {
            self.key_state[idx] = key_state_byte(pressed);
        }
    }

    /// Raw byte at index.
    fn key(&self, idx: KeyIdx) -> u8 {
        self.key_state[idx.as_index()]
    }

    /// True if currently pressed.
    /// NOTE: pressed => 0x00, released => 0x80.
    fn key_pressed(&self, idx: KeyIdx) -> bool {
        self.key(idx) == 0x00
    }

    fn get_key_states(&self) -> [u8; 22] {
        self.key_state
    }
}

/// Public handle shared between the render/event thread and any legacy-logic thread.
/// Cloneable (Arc).
#[derive(Debug, Clone)]
pub struct KeyboardHandler {
    inner: Arc<(Mutex<KeyboardHandlerInner>, Condvar)>,
}

impl Default for KeyboardHandler {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyboardHandler {
    pub fn new() -> Self {
        Self {
            inner: Arc::new((
                Mutex::new(KeyboardHandlerInner {
                    key_state: [0x80; 22],
                    keypress_snapshot: 0,         // u16, DS:0691
                    keypress_counter: 0,          // u16, DS:0693
                    keypress_counter_deadline: 0, // DS:6E00 (timeout/debounce in original code)
                    saved_keypress_counter: 0,    // DS:6150 (used in original for some reason)
                    room_request: None,
                    menu: std::collections::VecDeque::new(),
                }),
                Condvar::new(),
            )),
        }
    }

    #[inline]
    pub fn save_keypress_counter(&self) -> u32 {
        let (lock, _) = &*self.inner;
        let mut kb = lock.lock().expect("save_keypress_counter lock");
        kb.saved_keypress_counter = kb.keypress_counter;
        kb.keypress_counter
    }

    #[inline]
    pub fn saved_keypress_counter(&self) -> u32 {
        let (lock, _) = &*self.inner;
        let kb = lock.lock().expect("saved_keypress_counter lock");
        kb.saved_keypress_counter
    }

    #[inline]
    pub fn keypress_counter(&self) -> u32 {
        let (lock, _) = &*self.inner;
        let kb = lock.lock().expect("keypress_counter lock");
        kb.keypress_counter
    }

    /// The player did this to the start menu (a key, the pointer). The
    /// oldest are dropped when they are not being read.
    pub fn push_menu(&self, input: crate::menu::Input) {
        const KEPT: usize = 32;
        let (lock, cv) = &*self.inner;
        let mut kb = lock.lock().expect("push_menu lock");
        if kb.menu.len() >= KEPT {
            kb.menu.pop_front();
        }
        kb.menu.push_back(input);
        cv.notify_all();
    }

    /// What was done to the start menu since last asked, oldest first.
    pub fn take_menu(&self) -> Vec<crate::menu::Input> {
        let (lock, _) = &*self.inner;
        lock.lock()
            .expect("take_menu lock")
            .menu
            .drain(..)
            .collect()
    }

    /// Debug: ask the game to jump to `scene` (0 = alley, 1..=7 = rooms, or
    /// [`BONUS_REQUEST`]).
    pub fn request_room(&self, scene: u8) {
        let (lock, _) = &*self.inner;
        lock.lock().expect("request_room lock").room_request = Some(scene);
    }

    /// Take the pending room jump, if any.
    pub fn take_room_request(&self) -> Option<u8> {
        let (lock, _) = &*self.inner;
        lock.lock()
            .expect("take_room_request lock")
            .room_request
            .take()
    }

    /// Call this from the winit event loop for every key press/release.
    /// This replaces the old "ISR writes bytes into memory".
    pub fn handle_key_event(&self, code: KeyCode, pressed: bool) {
        if keycode_to_keyidx(code).is_none() {
            return;
        }

        let (lock, cv) = &*self.inner;
        let mut kb = lock.lock().expect("handle_key_event lock");

        kb.set_key(code, pressed);

        cv.notify_all();
    }

    /// Snapshot the full 22-byte table, like reading DS:06A1..06B6.
    #[inline]
    pub fn get_key_states(&self) -> [u8; 22] {
        let (lock, _) = &*self.inner;
        let kb = lock.lock().expect("get_key_states lock");
        kb.get_key_states()
    }

    /// Non-blocking check. This is how you replace
    /// `if (memory[key] == DOWN) { ... }` in update().
    #[inline]
    pub fn key_pressed(&self, key: KeyIdx) -> bool {
        let (lock, _) = &*self.inner;

        let kb = lock.lock().expect("key_pressed lock");

        kb.key_pressed(key)
    }

    pub fn wait_for_any_keypress(&self) {
        let (lock, cv) = &*self.inner;
        let mut kb = lock.lock().expect("wait_for_any_keypress lock");

        let start = kb.keypress_counter;
        while kb.keypress_counter == start {
            kb = cv.wait(kb).expect("wait_for_any_keypress cv.wait");
        }

        // consume snapshot, like acknowledging the event
        debug!("wait_for_any_keypress woke up {}", kb.keypress_counter);
        kb.keypress_snapshot = kb.keypress_counter;
    }

    /// Count every key pressed so far as seen (as waiting for a key does).
    pub fn acknowledge_keys(&self) {
        let (lock, _) = &*self.inner;
        let mut kb = lock.lock().expect("acknowledge_keys lock");
        kb.keypress_snapshot = kb.keypress_counter;
    }

    /// Optional helper if old code asks:
    /// "has anything new been pressed since last time I checked?"
    pub fn new_key_since_snapshot(&self) -> bool {
        let (lock, _) = &*self.inner;
        let kb = lock.lock().expect("new_key_since_snapshot lock");
        kb.keypress_counter != kb.keypress_snapshot
    }

    pub fn check_keycode_array(&self, codes: &[KeyCode]) -> Vec<bool> {
        let (lock, _) = &*self.inner;
        let kb = lock.lock().expect("check_keycode_array lock");

        codes
            .iter()
            .map(|&code| kb.key_pressed(keycode_to_keyidx(code).expect("unknown keycode")))
            .collect::<Vec<bool>>()
    }

    pub fn check_keys(&self) -> Vec<bool> {
        let (lock, _) = &*self.inner;
        let kb = lock.lock().expect("check_keys lock");

        kb.key_state
            .iter()
            .map(|released| !released.eq(&0x80))
            .collect::<Vec<bool>>()
    }
}
