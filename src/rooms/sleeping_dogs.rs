use crate::cga::cga_emu::CGAEmulator;
use crate::room::RoomId;
use crate::rooms::room::Room;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SleepingDogs {}

impl Room for SleepingDogs {
    fn room(&self) -> RoomId {
        RoomId::SleepingDogsRoom
    }

    fn init(&mut self, _gc: &mut CGAEmulator) {}
}
