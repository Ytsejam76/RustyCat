use crate::blitting::bitblt_blocks;
use crate::cat_state::Cat;
use crate::cga::cga_emu::CGAEmulator;
use crate::room::RoomId;
use crate::rooms::room::Room;
use crate::types::{BlockDesc, HorizDirection, MemoryReference};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FishbowlRoom {
    event_active: bool,               // u8, DS:0552
    last_sidewalk_zone_idx: u32,      // u16, DS:32B6 — last zone visited (word)
    sidewalk_zone_counters: [u8; 40], // DS:328E..32B5 — per-zone counters (0..4)
}

impl FishbowlRoom {
    /// CS:1723:3445 — increment per-zone counters while the cat walks near the sidewalk.
    pub(crate) fn update_sidewalk_zone_interest(&mut self, gc: &mut CGAEmulator, cat: &Cat) {
        if cat.y < 180 {
            return;
        }

        if cat.horiz_dir == HorizDirection::Still {
            return;
        }

        // zone = ((x + 12) >> 3), max 0x27
        let zone = ((cat.x + 12) >> 3) as usize;
        if zone > 0x27 {
            return;
        }

        // skip if unchanged
        if self.last_sidewalk_zone_idx == zone as u32 {
            return;
        }
        self.last_sidewalk_zone_idx = zone as u32;

        // increment counter up to 4, and notify
        let cnt = &mut self.sidewalk_zone_counters[zone]; // DS:328E + zone
        if *cnt < 4 {
            *cnt += 1;
            self.on_sidewalk_zone_increment(gc, zone);
        }
    }

    /// CS:1723:347F — draw/update the small vertical marker for a sidewalk zone.
    fn on_sidewalk_zone_increment(&mut self, gc: &mut CGAEmulator, zone_idx: usize) {
        let level = self.sidewalk_zone_counters[zone_idx].min(4).max(1);
        let src_offset = 0x32B8usize + (level as usize) * 10;
        let dest_offset = 0x1E00usize + (zone_idx << 1);

        bitblt_blocks(
            gc,
            dest_offset,
            &MemoryReference::from_addr(src_offset as u16, BlockDesc::new(5, 1)),
        );
    }
}

impl Default for FishbowlRoom {
    fn default() -> Self {
        Self {
            event_active: false,
            last_sidewalk_zone_idx: 0,
            sidewalk_zone_counters: [0; 40],
        }
    }
}

impl Room for FishbowlRoom {
    fn room(&self) -> RoomId {
        RoomId::FishbowlRoom
    }

    fn init(&mut self, _gc: &mut CGAEmulator) {
        self.event_active = false;
        self.last_sidewalk_zone_idx = 0;
        self.sidewalk_zone_counters.fill(0);
    }

    fn fishbowl_event_active(&self) -> bool {
        self.event_active
    }

    fn set_fishbowl_event_active(&mut self, active: bool) {
        self.event_active = active;
    }

    fn clear_fishbowl_event_active(&mut self) {
        self.event_active = false;
    }
}
