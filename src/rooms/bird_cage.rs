use crate::cga::cga_emu::CGAEmulator;
use crate::room::RoomId;
use crate::rooms::room::Room;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BirdCage {}

impl Room for BirdCage {
    fn room(&self) -> RoomId {
        RoomId::BirdCageRoom
    }

    fn init(&mut self, _gc: &mut CGAEmulator) {}
}
