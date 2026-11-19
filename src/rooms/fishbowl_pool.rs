use crate::cga::cga_emu::CGAEmulator;
use crate::room::RoomId;
use crate::rooms::room::Room;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FishbowlPool;

impl Room for FishbowlPool {
    fn room(&self) -> RoomId {
        RoomId::FishbowlPool
    }

    fn init(&mut self, _gc: &mut CGAEmulator) {}
}
