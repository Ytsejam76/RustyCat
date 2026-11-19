use crate::cga::cga_emu::CGAEmulator;
use crate::room::RoomId;
use crate::rooms::room::Room;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CupidLove {}

impl Room for CupidLove {
    fn room(&self) -> RoomId {
        RoomId::CupidLoveRoom
    }

    fn init(&mut self, _gc: &mut CGAEmulator) {}
}
