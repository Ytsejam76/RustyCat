use crate::collidable::{Bounds, Collidable};

pub(crate) const HOTSPOT_COUNT: usize = 24;

#[derive(Clone, Default)]
pub struct Hotspots {
    pub hotspot_scan_index: u16,         // DS:3511 (word) — loop index 0..23
    pub hotspot_hit_count_this_tick: u8, // DS:351B (byte) — hit counter per pass
    pub hotspot_fired_flags: [u8; HOTSPOT_COUNT], // DS:34A7 (byte[24]) — fired flags
    pub hotspot_x_table: [u16; HOTSPOT_COUNT], // DS:3447 (word[24]) — hotspot X (word pixels)
    pub hotspot_y_table: [u8; HOTSPOT_COUNT], // DS:3477 (byte[24]) — hotspot Y (rows)
    pub pool_cupid_gate_timer: u8,       // DS:3410 (byte) — gate timer (counts down to zero)
}

impl Collidable for Hotspots {
    fn x(&self) -> u32 {
        0
    }

    fn y(&self) -> u32 {
        0
    }

    fn bounds(&self) -> Bounds {
        Bounds::default()
    }
}

// ex:set ts=4 sw=4 et:
