use crate::{cat_state::Cat, cga::cga_emu::CGAEmulator, room::RoomId};

pub(crate) trait Room {
    fn init(&mut self, gc: &mut CGAEmulator);
    fn room(&self) -> RoomId;

    /// Whether this room has been ported. Unported rooms send the cat straight
    /// back to the alley.
    fn implemented(&self) -> bool {
        false
    }

    /// CS:2790 — draw the room.
    fn draw(&mut self, _gc: &mut CGAEmulator) {}

    /// DS:2650/2652 — point the cat is swatted toward when the broom hits it.
    fn swat_anchor(&self) -> (u32, u32) {
        (0, 0)
    }

    /// Room-specific per-frame logic. Returns true when the cat reached the
    /// room's exit to the next scene (fishbowl room: dove into the bowl, DS:0554).
    fn tick(&mut self, _gc: &mut CGAEmulator, _cat: &Cat) -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MainOutsideRoom;

impl Room for MainOutsideRoom {
    fn init(&mut self, _gc: &mut CGAEmulator) {}

    fn room(&self) -> RoomId {
        RoomId::MainOutside
    }

    fn implemented(&self) -> bool {
        true
    }
}
