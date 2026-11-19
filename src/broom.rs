#![allow(unused)]
/// Broom controller state (outside room).
/// Addresses in comments map to the original DS block.

#[derive(Debug, Clone)]
pub struct Broom {
    // ── timers / randomness ─────────────────────────────────────────────────────
    pub tick_anchor_dx: u16,          // DS:328C — last BIOS tick snapshot
    pub room_periods: &'static [u16], // DS:32F2.. — per-room tick periods
    pub noise_counter: u8,            // DS:32EA
    pub noise_mask: u8,               // DS:32EB

    // ── position / velocity / step ─────────────────────────────────────────────
    pub x: u16,            // DS:327D — multiple of 8
    pub y: u8,             // DS:327F — 0..0xA5
    pub dx: i8,            // DS:3280 — −1/0/+1
    pub dy: i8,            // DS:3281 — −1/0/+1
    pub prev_x: u16,       // DS:32EF
    pub prev_y: u8,        // DS:32F1
    pub step_counter: u16, // DS:327A — advances by 2

    // ── steering helpers (derived each tick) ───────────────────────────────────
    pub x_sign_to_cat: i8,   // DS:32ED — ±1
    pub y_sign_to_cat: i8,   // DS:32EE — ±1
    pub proximity_score: u8, // DS:32EC

    // ── drawing / save-under ───────────────────────────────────────────────────
    pub sweep_backbuf: u16,  // DS:3282
    pub vmem_offset: u16,    // DS:3284
    pub sweep_changed: bool, // DS:3286 — set when a footprint was decremented

    // ── targeting / footprints ─────────────────────────────────────────────────
    pub target_zone: u16,     // DS:328A — 0..0x27
    pub footprints: [u8; 40], // DS:328E..32B5 — 0..4 per zone
}

impl Default for Broom {
    fn default() -> Self {
        Self {
            tick_anchor_dx: 0,
            room_periods: &[],
            noise_counter: 0,
            noise_mask: 0,

            x: 0,
            y: 0,
            dx: 0,
            dy: 0,
            prev_x: 0,
            prev_y: 0,
            step_counter: 0,

            x_sign_to_cat: 0,
            y_sign_to_cat: 0,
            proximity_score: 0,

            sweep_backbuf: 0,
            vmem_offset: 0,
            sweep_changed: false,

            target_zone: 0,
            footprints: [0; 40],
        }
    }
}

impl Broom {
    /// Initialize the broom controller with a per-room period table.
    /// All runtime state starts at 0; footprints are cleared.
    #[inline]
    pub fn new(room_periods: &'static [u16]) -> Self {
        Self {
            room_periods,
            ..Default::default()
        }
    }

    /// Same as `new`, but lets you seed an initial position (x must be 8-pixel aligned).
    #[inline]
    pub fn with_position(room_periods: &'static [u16], x: u16, y: u8) -> Self {
        let mut b = Self::new(room_periods);
        b.x = x & 0xFFF8;
        b.y = y.min(0xA5);
        b
    }

    /// Clear all footprints (set all zones to 0) and mark as changed=false.
    #[inline]
    pub fn clear_footprints(&mut self) {
        self.footprints.fill(0);
        self.sweep_changed = false;
    }
}
