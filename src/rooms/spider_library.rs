use crate::cga::cga_emu::CGAEmulator;
use crate::room::RoomId;
use crate::rooms::room::Room;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SpiderLibrary {}

impl Room for SpiderLibrary {
    fn room(&self) -> RoomId {
        RoomId::SpiderLibraryRoom
    }

    fn init(&mut self, _gc: &mut CGAEmulator) {}
}
