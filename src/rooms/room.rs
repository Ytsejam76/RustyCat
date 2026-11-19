use crate::{cga::cga_emu::CGAEmulator, room::RoomId};

pub(crate) trait Room {
    fn init(&mut self, gc: &mut CGAEmulator);
    fn room(&self) -> RoomId;

    fn fishbowl_event_active(&self) -> bool {
        false
    }

    fn set_fishbowl_event_active(&mut self, _active: bool) {}

    fn clear_fishbowl_event_active(&mut self) {}
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MainOutsideRoom;

impl Room for MainOutsideRoom {
    fn init(&mut self, _gc: &mut CGAEmulator) {}

    fn room(&self) -> RoomId {
        RoomId::MainOutside
    }
}
