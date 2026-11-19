// just a wrapper on u16 for block index.
// they are always packed as Height|Width
use std::fmt::Display;

use crate::game_data::ds;

/// Sprite/tile block geometry for CGA blitters.
///
/// Units
/// - `width`:  **words** per row (1 word = 2 bytes = 8 CGA pixels in the current CGA mode).
/// - `height`: **scanlines** (vertical pixels).
/// - `stride`: **source row stride** in words. This is how far the source
///   advances between rows, regardless of how many words you actually copy.
///   By default `stride == width` (packed rows).
///
/// Notes
/// - Clipping a row (e.g., copy 2 words from a 3-word row) changes `width`
///   (visible copy count), **not** `stride` (row advance).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BlockDesc {
    width: u8,  // words
    height: u8, // scanlines
    stride: u8, // words between rows
}

impl From<u16> for BlockDesc {
    fn from(idx: u16) -> Self {
        Self::new_packed(idx)
    }
}

impl From<BlockDesc> for u16 {
    fn from(b: BlockDesc) -> Self {
        b.idx()
    }
}

impl BlockDesc {
    /// Create a packed block (stride = width).
    pub const fn new(height: u8, width: u8) -> Self {
        Self {
            width,
            height,
            stride: width,
        }
    }

    /// Override the source row stride (in words).
    pub const fn with_stride(mut self, stride: u8) -> Self {
        self.stride = stride;
        self
    }

    /// Construct from BIOS/asm packed CX: 0xHHWW (H=height rows, W=width words).
    pub const fn from_packed_cx(cx: u16) -> Self {
        let (width, height) = Self::unpack(cx);
        Self {
            width,
            height,
            stride: width,
        }
    }

    /// Return BIOS/asm packed CX: 0xHHWW (H=height rows, W=width words).
    #[inline]
    pub const fn to_packed_cx(&self) -> u16 {
        Self::pack(self.width, self.height)
    }

    #[inline]
    pub fn idx(&self) -> u16 {
        self.to_packed_cx()
    }

    #[inline]
    const fn new_packed(idx: u16) -> Self {
        Self::from_packed_cx(idx)
    }

    #[inline]
    const fn unpack(packed: u16) -> (u8, u8) {
        ((packed & 0xFF) as u8, ((packed >> 8) & 0xFF) as u8) // (width, height)
    }

    #[inline]
    const fn pack(width: u8, height: u8) -> u16 {
        ((height as u16) << 8) | (width as u16)
    }

    #[inline]
    pub const fn width(&self) -> usize {
        self.width as usize
    }

    #[inline]
    pub const fn height(&self) -> usize {
        self.height as usize
    }

    #[inline]
    pub fn stride(&self) -> usize {
        self.stride as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Eq)]
pub enum HorizDirection {
    #[default]
    Still = 0,
    Leftward = -1,
    Rightward = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Eq)]
pub enum VertDirection {
    #[default]
    Still = 0,
    Upward = -1,
    Downward = 1,
}

impl From<HorizDirection> for i32 {
    fn from(val: HorizDirection) -> Self {
        match val {
            HorizDirection::Still => 0,
            HorizDirection::Leftward => -1,
            HorizDirection::Rightward => 1,
        }
    }
}

impl From<VertDirection> for i32 {
    fn from(val: VertDirection) -> Self {
        match val {
            VertDirection::Still => 0,
            VertDirection::Upward => -1,
            VertDirection::Downward => 1,
        }
    }
}

impl std::ops::Add<i32> for HorizDirection {
    type Output = i32;

    fn add(self, rhs: i32) -> Self::Output {
        match self {
            HorizDirection::Still => rhs,
            HorizDirection::Rightward => rhs + 1,
            HorizDirection::Leftward => rhs - 1,
        }
    }
}

impl std::ops::Add<i32> for VertDirection {
    type Output = i32;

    fn add(self, rhs: i32) -> Self::Output {
        match self {
            VertDirection::Still => rhs,
            VertDirection::Downward => rhs + 1,
            VertDirection::Upward => rhs - 1,
        }
    }
}

impl std::ops::Add<HorizDirection> for i32 {
    type Output = i32;

    fn add(self, rhs: HorizDirection) -> Self::Output {
        self + match rhs {
            HorizDirection::Still => 0,
            HorizDirection::Rightward => 1,
            HorizDirection::Leftward => -1,
        }
    }
}

impl std::ops::Add<VertDirection> for i32 {
    type Output = i32;

    fn add(self, rhs: VertDirection) -> Self::Output {
        self + match rhs {
            VertDirection::Still => 0,
            VertDirection::Downward => 1,
            VertDirection::Upward => -1,
        }
    }
}

impl std::ops::AddAssign<HorizDirection> for i32 {
    fn add_assign(&mut self, rhs: HorizDirection) {
        *self = *self + rhs;
    }
}

impl std::ops::AddAssign<VertDirection> for i32 {
    fn add_assign(&mut self, rhs: VertDirection) {
        *self = *self + rhs;
    }
}

impl HorizDirection {
    #[allow(non_upper_case_globals)]
    pub const LeftOrUp: Self = HorizDirection::Leftward;
    #[allow(non_upper_case_globals)]
    pub const RightOrDown: Self = HorizDirection::Rightward;

    pub fn is_still(&self) -> bool {
        *self == HorizDirection::Still
    }

    pub fn turn_around(&self) -> HorizDirection {
        match self {
            HorizDirection::Still => HorizDirection::Still,
            HorizDirection::Leftward => HorizDirection::Rightward,
            HorizDirection::Rightward => HorizDirection::Leftward,
        }
    }
}

impl VertDirection {
    #[allow(non_upper_case_globals)]
    pub const LeftOrUp: Self = VertDirection::Upward;
    #[allow(non_upper_case_globals)]
    pub const RightOrDown: Self = VertDirection::Downward;

    pub fn is_still(&self) -> bool {
        *self == VertDirection::Still
    }

    pub fn turn_around(&self) -> VertDirection {
        match self {
            VertDirection::Still => VertDirection::Still,
            VertDirection::Upward => VertDirection::Downward,
            VertDirection::Downward => VertDirection::Upward,
        }
    }
}

/// Backward-compat alias for existing horizontal uses.
pub type Direction = HorizDirection;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SlotId(u16);

impl SlotId {
    pub(crate) fn new(value: u16) -> Self {
        SlotId(value)
    }

    pub(crate) fn as_usize(self) -> usize {
        self.0 as usize
    }

    pub(crate) fn as_u16(self) -> u16 {
        self.0
    }
}

/// Container describing the geometry of a memory block (row/column layout).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct MemoryBlock {
    pub(crate) addr: u16,       // For MemoryDump: byte addr. For Slot: slot id.
    pub(crate) desc: BlockDesc, // Geometry
    pub(crate) offset_w: u16,   // Word offset inside the slot buffer (slots only)
}

impl PartialOrd for MemoryBlock {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.addr.cmp(&other.addr))
    }
}

impl MemoryBlock {
    pub const fn new(addr: u16, desc: BlockDesc) -> Self {
        Self {
            addr,
            desc,
            offset_w: 0,
        }
    }

    pub fn addr(&self) -> u16 {
        self.addr
    }

    #[inline]
    #[allow(dead_code)]
    pub fn offset_words(&self) -> usize {
        self.offset_w as usize
    }

    #[inline]
    #[allow(dead_code)] // Available for callers that need in-slot offsets
    pub fn with_offset_words(mut self, offset_words: usize) -> Self {
        self.offset_w = offset_words as u16;
        self
    }

    pub fn desc(&self) -> BlockDesc {
        self.desc
    }

    pub fn add(&mut self, val: u16) {
        self.addr += val;
    }
}

/// Typed reference to a block living in one of the engine’s memory spaces.
///
/// Variants
/// - `MemoryDump`: block in the original data segment loaded from `cat.exe`
///   (see [`crate::game_data`]); `addr` is a DS byte offset, even or odd.
/// - `Slot`:       generic CPU buffer owned by the engine (slot id in `addr`, 0 = global).
///
/// Equality/Ordering
/// - `PartialEq<u16/usize>` compares the **byte address** only.
/// - `PartialOrd` on the inner block orders by **byte address** only.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(crate) enum MemoryReference {
    MemoryDump(MemoryBlock),
    Slot {
        slot: SlotId,
        desc: BlockDesc,
        offset_words: u16,
    },
}

impl PartialEq<u16> for MemoryReference {
    fn eq(&self, other: &u16) -> bool {
        self.addr() == (*other).into()
    }
}

impl PartialEq<usize> for MemoryReference {
    fn eq(&self, other: &usize) -> bool {
        self.addr() == *other
    }
}

impl From<MemoryReference> for usize {
    fn from(mr: MemoryReference) -> Self {
        mr.addr()
    }
}

impl Display for MemoryReference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MemoryReference::MemoryDump(data) => write!(
                f,
                "Dump({:04X}, ({},{}))",
                data.addr,
                data.desc.width(),
                data.desc.height()
            ),
            MemoryReference::Slot {
                slot,
                desc,
                offset_words,
            } => {
                write!(
                    f,
                    "BackBuffer({:04X}, ({},{}), +{})",
                    slot.as_u16(),
                    desc.width(),
                    desc.height(),
                    offset_words
                )
            }
        }
    }
}

impl Default for MemoryReference {
    fn default() -> Self {
        MemoryReference::MemoryDump(MemoryBlock::default())
    }
}

impl MemoryReference {
    #[inline]
    /// Sprite whose address is stored at DS:`addr` and whose packed geometry is at DS:`idx`.
    pub fn from_mem(addr: usize, idx: usize) -> Self {
        let ds = ds();
        MemoryReference::MemoryDump(MemoryBlock::new(
            ds.peek_16(addr),
            BlockDesc::from_packed_cx(ds.peek_16(idx)),
        ))
    }

    #[inline]
    pub const fn from_addr(addr: u16, desc: BlockDesc) -> Self {
        MemoryReference::MemoryDump(MemoryBlock::new(addr, desc))
    }

    #[inline]
    pub(crate) fn slot(slot_id: SlotId, desc: BlockDesc) -> Self {
        MemoryReference::Slot {
            slot: slot_id,
            desc,
            offset_words: 0,
        }
    }

    #[inline]
    pub(crate) fn global_slot(desc: BlockDesc) -> Self {
        MemoryReference::slot(SlotId::default(), desc)
    }

    #[inline]
    pub fn with_offset(self, offset_words: usize) -> Self {
        match self {
            MemoryReference::Slot { slot, desc, .. } => MemoryReference::Slot {
                slot,
                desc,
                offset_words: offset_words as u16,
            },
            other => other,
        }
    }

    #[inline]
    pub fn set_desc(&mut self, new_desc: BlockDesc) {
        match self {
            MemoryReference::MemoryDump(data) => data.desc = new_desc,
            MemoryReference::Slot { desc, .. } => {
                *desc = new_desc;
            }
        }
    }

    #[inline]
    pub fn with_desc(mut self, desc: BlockDesc) -> Self {
        self.set_desc(desc);
        self
    }

    #[inline]
    pub fn desc(&self) -> BlockDesc {
        match self {
            MemoryReference::MemoryDump(data) => data.desc(),
            MemoryReference::Slot { desc, .. } => *desc,
        }
    }

    #[inline]
    pub fn width(&self) -> usize {
        self.desc().width()
    }

    #[inline]
    pub fn height(&self) -> usize {
        self.desc().height()
    }

    #[inline]
    /// address in bytes (for CGA blitters)
    pub fn addr(&self) -> usize {
        match self {
            MemoryReference::MemoryDump(data) => data.addr().into(),
            MemoryReference::Slot { slot, .. } => slot.as_usize(),
        }
    }

    #[inline]
    pub fn add(&mut self, val: u16) {
        match self {
            MemoryReference::MemoryDump(data) => data.add(val),
            _ => panic!("Cannot modify address of non MemoryDump reference"),
        }
    }
}

#[test]
fn packed_constants_match_asm() {
    let d = BlockDesc::new(12, 2);
    assert_eq!(d.to_packed_cx(), 0x0C02);

    let d = BlockDesc::new(6, 2);
    assert_eq!(d.to_packed_cx(), 0x0602);

    let d = BlockDesc::from_packed_cx(0x0C02);
    assert_eq!((d.height(), d.width()), (12, 2));
}
