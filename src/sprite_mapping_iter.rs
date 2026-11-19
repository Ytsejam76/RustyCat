use crate::game_data::ds;
use crate::types::{BlockDesc, MemoryBlock, MemoryReference};

#[derive(Debug, Clone, Copy)]
pub(crate) struct SpriteMapping {
    pub(crate) source: MemoryReference,
    pub(crate) dest: usize,
    pub(crate) width_bytes: usize,
    pub(crate) height: usize,
}

#[derive(Debug)]
/// Iterator over sprite copy instructions (source and destination offsets).
pub(crate) struct SpriteMappingIter<'a> {
    width: u8,
    height: u8,
    data: &'a [u8],
    offset: usize,
}

impl<'a> Iterator for SpriteMappingIter<'a> {
    type Item = SpriteMapping;

    fn next(&mut self) -> Option<Self::Item> {
        if self.offset + 2 > self.data.len() {
            return None;
        }

        let source = u16::from_le_bytes([self.data[self.offset], self.data[self.offset + 1]]);
        if source == 0xFFFF || self.offset + 2 > self.data.len() {
            return None;
        }

        let dest = u16::from_le_bytes([self.data[self.offset + 2], self.data[self.offset + 3]]);
        self.offset += 4;

        let width_words = (self.width as usize).div_ceil(2); // round up to words
        let desc = BlockDesc::new(self.height, width_words as u8);
        let source_ref = MemoryReference::MemoryDump(MemoryBlock::new(source, desc));

        Some(SpriteMapping {
            source: source_ref,
            dest: dest.into(),
            width_bytes: self.width as usize,
            height: self.height as usize,
        })
    }
}

impl SpriteMappingIter<'_> {
    pub(crate) fn new(data: &[u8]) -> Option<SpriteMappingIter<'_>> {
        if data.len() < 2 {
            return None;
        }

        Some(SpriteMappingIter {
            width: data[0],
            height: data[1],
            data,
            offset: 2,
        })
    }

    pub(crate) fn from_reference(reference: MemoryReference) -> Option<SpriteMappingIter<'static>> {
        match reference {
            MemoryReference::MemoryDump(block) => {
                let start = block.addr() as usize;
                SpriteMappingIter::new(&ds()[start..])
            }
            MemoryReference::Slot { .. } => None,
        }
    }
}
