// This is stored as a word at address DS:0004 (room id).

#![allow(unused)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
#[derive(Default)]
pub(crate) enum RoomId {
    // DS:0004, u8
    #[default]
    MainOutside = 0,
    FishbowlRoom = 1,
    FishbowlPool = 2,
    SpiderLibraryRoom = 3,
    SwissCheeseRoom = 4,
    BirdCageRoom = 5,
    SleepingDogsRoom = 6,
    CupidLoveRoom = 7,
    Invalid = 0xFF,
}

impl From<usize> for RoomId {
    fn from(value: usize) -> Self {
        match value {
            0 => Self::MainOutside,
            1 => Self::FishbowlRoom,
            2 => Self::FishbowlPool,
            3 => Self::SpiderLibraryRoom,
            4 => Self::SwissCheeseRoom,
            5 => Self::BirdCageRoom,
            6 => Self::SleepingDogsRoom,
            7 => Self::CupidLoveRoom,
            _ => Self::Invalid,
        }
    }
}

impl From<RoomId> for usize {
    #[inline]
    fn from(room: RoomId) -> usize {
        room as u8 as usize
    }
}

impl From<RoomId> for u8 {
    #[inline]
    fn from(room: RoomId) -> u8 {
        room as u8
    }
}
