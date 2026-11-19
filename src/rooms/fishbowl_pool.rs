use crate::cga::cga_emu::CGAEmulator;
use crate::room::RoomId;
use crate::rooms::room::Room;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FishbowlPool {
    event_active: bool,
}

impl Room for FishbowlPool {
    fn room(&self) -> RoomId {
        RoomId::FishbowlPool
    }

    fn init(&mut self, _gc: &mut CGAEmulator) {
        self.event_active = false;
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
