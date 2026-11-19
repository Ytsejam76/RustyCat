use crate::cga::cga_emu::CGAEmulator;
use crate::room::RoomId;
use crate::rooms::room::Room;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SwissCheese {}

impl Room for SwissCheese {
    fn room(&self) -> RoomId {
        RoomId::SwissCheeseRoom
    }

    fn init(&mut self, _gc: &mut CGAEmulator) {}
}
