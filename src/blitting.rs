use crate::cat_state::Cat;
use crate::cga::cga_emu::*;
use crate::game_data::ds;
use crate::scene::{CatInfo, CatPatch, Eating, MouseInfo};
use crate::screen_elements::ScreenElement;
use crate::screen_metrics::SCREEN;
use crate::sprite_mapping_iter::{SpriteMapping, SpriteMappingIter};
use crate::types::{BlockDesc, MemoryBlock, MemoryReference, SlotId};
use bytemuck::cast_slice;
use log::{debug, trace};
use std::cell::UnsafeCell;
use std::sync::OnceLock;

#[inline]
pub(crate) fn rcr(value: u8, count: u32, mut carry: bool) -> (u8, bool) {
    let mut result = value;
    for _ in 0..count {
        let new_carry = (result & 0x01) != 0;
        result = (result >> 1) | if carry { 0x80 } else { 0x00 };
        carry = new_carry;
    }
    (result, carry)
}

#[inline]
pub(crate) fn rcl(value: u8, count: u32, mut carry: bool) -> (u8, bool) {
    let mut result = value;
    for _ in 0..count {
        let new_carry = (result & 0x80) != 0;
        result = (result << 1) | if carry { 0x01 } else { 0x00 };
        carry = new_carry;
    }
    (result, carry)
}

#[inline]
pub(crate) fn compute_offset(x: u32, y: u32) -> usize {
    let mut off = (y as usize) * SCREEN.words_per_line;

    if (y & 1) != 0 {
        off += SCREEN.plane_offset - SCREEN.words_per_line;
    }

    off + ((x as usize) >> 2)
}

/// Owns save-under buffers and hands out slot ids (handles).
#[derive(Clone)]
struct BackBufferSlots {
    slots: Vec<Vec<u16>>, // slot 0 = global
}

struct SlotBankCell(UnsafeCell<BackBufferSlots>);

// Single-threaded assumption; exposed via unsafe interior mutability helpers.
unsafe impl Sync for SlotBankCell {}

static SLOT_BANK: OnceLock<SlotBankCell> = OnceLock::new();

impl BackBufferSlots {
    pub(crate) fn new(global_words: usize) -> Self {
        Self {
            slots: vec![vec![0u16; global_words]],
        }
    }

    /// Register a new buffer sized by its block desc and return its slot id (index).
    pub(crate) fn register(&mut self, desc: BlockDesc) -> SlotId {
        let words = desc.width() * desc.height();
        self.slots.push(vec![0u16; words]);
        SlotId::new((self.slots.len() - 1) as u16)
    }
}

pub(crate) enum ReadSlice {
    Static(&'static [u16]),
    Owned(Vec<u16>),
}

fn slots() -> &'static BackBufferSlots {
    unsafe { &*SLOT_BANK.get().expect("slot bank not initialized").0.get() }
}

fn slots_mut() -> &'static mut BackBufferSlots {
    unsafe { &mut *SLOT_BANK.get().expect("slot bank not initialized").0.get() }
}

pub(crate) fn copy_reference_to_u16_buffer(dest: &mut [u16], reference: MemoryReference) {
    let expected_len = dest.len();
    let desc = reference.desc();
    let source_len = desc.height() * desc.width();
    assert_eq!(
        expected_len, source_len,
        "destination size differs from reference geometry"
    );

    let source = match reference {
        MemoryReference::MemoryDump(data) => ds().words(data.addr().into(), source_len),
        MemoryReference::Slot { .. } => {
            panic!("copy_reference_to_u16_buffer does not support slots")
        }
    };

    dest.copy_from_slice(source);
}

pub(crate) fn slot_words(reference: MemoryReference, len_words: usize) -> &'static [u16] {
    match reference {
        MemoryReference::Slot {
            slot, offset_words, ..
        } => {
            let bank = slots();
            let idx = slot.as_usize();
            let valid_idx = if idx < bank.slots.len() { idx } else { 0 };
            let buffer = bank.slots.get(valid_idx).expect("global slot missing");
            let start = offset_words as usize;
            let end = start + len_words;
            debug_assert!(buffer.len() >= end);
            unsafe { std::slice::from_raw_parts(buffer.as_ptr().add(start), len_words) }
        }
        _ => panic!("slot_words requires a slot reference"),
    }
}

pub(crate) fn slot_words_mut(reference: MemoryReference, len_words: usize) -> &'static mut [u16] {
    match reference {
        MemoryReference::Slot {
            slot, offset_words, ..
        } => {
            let bank = slots_mut();
            let idx = slot.as_usize();
            let valid_idx = if idx < bank.slots.len() { idx } else { 0 };
            let start = offset_words as usize;
            let end = start + len_words;
            let buffer = bank.slots.get_mut(valid_idx).expect("global slot missing");
            debug_assert!(buffer.len() >= end);
            unsafe { std::slice::from_raw_parts_mut(buffer.as_mut_ptr().add(start), len_words) }
        }
        _ => panic!("slot_words_mut requires a slot reference"),
    }
}

pub(crate) fn global_back_buffer(desc: BlockDesc) -> MemoryReference {
    MemoryReference::slot(SlotId::default(), desc)
}

fn readonly(bank: &BackBufferSlots, reference: MemoryReference, expected_len: usize) -> ReadSlice {
    match reference {
        MemoryReference::MemoryDump(data) => {
            ReadSlice::Static(ds().words(data.addr().into(), expected_len))
        }
        MemoryReference::Slot {
            slot, offset_words, ..
        } => {
            let idx = slot.as_usize();
            let slot_buf = bank
                .slots
                .get(idx)
                .unwrap_or_else(|| bank.slots.first().expect("global slot missing"));
            let start = offset_words as usize;
            let end = start + expected_len;
            debug_assert!(slot_buf.len() >= end);
            ReadSlice::Owned(slot_buf[start..end].to_vec())
        }
    }
}

fn writable(
    bank: &mut BackBufferSlots,
    reference: MemoryReference,
    expected_len: usize,
) -> &mut [u16] {
    let slice = match reference {
        MemoryReference::Slot { slot, .. } => {
            let idx = slot.as_usize();
            let valid_idx = if idx < bank.slots.len() { idx } else { 0 };
            bank.slots
                .get_mut(valid_idx)
                .expect("back buffer slot missing")
        }
        MemoryReference::MemoryDump(_) => {
            unreachable!("MemoryDump is read-only and should use readonly()")
        }
    };
    let start = match reference {
        MemoryReference::Slot { offset_words, .. } => offset_words as usize,
        _ => 0,
    };
    let end = start + expected_len;
    debug_assert!(slice.len() >= end);
    &mut slice[start..end]
}

pub(crate) fn init_slot_bank(global_desc: BlockDesc) -> MemoryReference {
    let words = global_desc.width() * global_desc.height();
    SLOT_BANK
        .set(SlotBankCell(UnsafeCell::new(BackBufferSlots::new(words))))
        .ok();
    MemoryReference::global_slot(global_desc)
}

pub(crate) fn allocate_slot(desc: BlockDesc) -> MemoryReference {
    let slot_id = slots_mut().register(desc);
    MemoryReference::slot(slot_id, desc)
}

/// CS::2d35 — Plots the cat sprite onto screen with masking and saves background.
pub(crate) fn plot_cat_and_bg(
    gc: &mut CGAEmulator,
    offset: usize,            // DI: screen offset to draw to (bytes)
    backbuf: MemoryReference, // BP: cat background save buffer
    sprite: MemoryReference,  // SI: cat sprite data
) {
    plot_and_save(gc, offset, backbuf, sprite, None);
}

/// [`plot_cat_and_bg`] for the cat itself: also notes the blit for the
/// modern look, which draws its own cat in its place.
pub(crate) fn plot_the_cat(
    gc: &mut CGAEmulator,
    offset: usize,
    backbuf: MemoryReference,
    sprite: MemoryReference,
    info: CatInfo,
) {
    plot_and_save(gc, offset, backbuf, sprite, Some(Noted::Cat(info)));
}

/// [`plot_cat_and_bg`] for a clothesline mouse: also notes the blit for the
/// modern look, which draws its own mouse in its place.
pub(crate) fn plot_the_mouse(
    gc: &mut CGAEmulator,
    offset: usize,
    backbuf: MemoryReference,
    sprite: MemoryReference,
    info: MouseInfo,
) {
    plot_and_save(gc, offset, backbuf, sprite, Some(Noted::Mouse(info)));
}

/// [`plot_cat_and_bg`] for mouse `i` of the Swiss cheese room's holes, whose
/// feet stand on row `lip` when it is all the way out: also notes the blit
/// for the modern look, which draws its own mouse in its place.
pub(crate) fn plot_the_hole_mouse(
    gc: &mut CGAEmulator,
    offset: usize,
    backbuf: MemoryReference,
    sprite: MemoryReference,
    i: usize,
    lip: u32,
) {
    plot_and_save(gc, offset, backbuf, sprite, Some(Noted::HoleMouse(i, lip)));
}

/// [`plot_cat_and_bg`] for the cat eating from a bowl: also notes the blit
/// for the modern look, which draws its own cat in its place.
pub(crate) fn plot_the_eating_cat(
    gc: &mut CGAEmulator,
    offset: usize,
    backbuf: MemoryReference,
    sprite: MemoryReference,
    eating: Eating,
) {
    plot_and_save(gc, offset, backbuf, sprite, Some(Noted::Eating(eating)));
}

/// What a blit drew, for the modern look.
#[derive(Clone, Copy)]
enum Noted {
    Cat(CatInfo),
    Mouse(MouseInfo),
    HoleMouse(usize, u32),
    Eating(Eating),
}

fn plot_and_save(
    gc: &mut CGAEmulator,
    offset: usize,
    backbuf: MemoryReference,
    sprite: MemoryReference,
    noted: Option<Noted>,
) {
    let desc = sprite.desc();
    let block_count = desc.height() as u32;
    let block_size = desc.width(); // in words (visible)
    let row_stride = match sprite {
        MemoryReference::Slot { .. } => block_size,
        _ => desc.stride(),
    };
    let sprite_words = block_count as usize * row_stride; // total words in source
    let bg_words = block_count as usize * block_size; // words we save/restore

    trace!("Sprite: {sprite:?}");
    let bank = slots_mut();
    let mut _sprite_buf: Option<Vec<u16>> = None;
    let sprite: &[u16] = match readonly(bank, sprite, sprite_words) {
        ReadSlice::Static(s) => s,
        ReadSlice::Owned(v) => {
            _sprite_buf = Some(v);
            _sprite_buf.as_deref().unwrap()
        }
    };

    let background = writable(bank, backbuf, bg_words);

    debug!("plot_cat_and_bg: offset={offset:04x}, block_size={block_size}");
    let start = offset;

    if offset & 1 == 0 {
        // Aligned path unchanged: word-based mask blit.
        let mut offset = offset / 2; // Convert to word offset
        let mut framebuffer = gc.get_framebuffer_u16_mut();
        for row in 0..(block_count as usize) {
            let b_offset = block_size * row;
            let line = &sprite[row * row_stride..row * row_stride + block_size];

            background[b_offset..b_offset + block_size]
                .copy_from_slice(&framebuffer[offset..offset + block_size]);

            for (dest, src_words) in framebuffer[offset..offset + block_size]
                .iter_mut()
                .zip(line.iter())
            {
                *dest &= *src_words;
            }

            offset ^= PLANE_OFFSET_W;
            if offset & PLANE_OFFSET_W == 0 {
                offset += WORDS_PER_LINE;
            }
        }
        if let Some(what) = noted {
            note(gc, start, block_size, sprite, row_stride, background, what);
        }
    } else {
        // Misaligned path: operate byte-wise to mimic 8088 unaligned word accesses.
        let mut dest = offset; // byte offset (odd)
        let mut framebuffer = gc.get_framebuffer_mut();

        for row in 0..(block_count as usize) {
            let b_offset = block_size * row;
            let line = &sprite[row * row_stride..row * row_stride + block_size];
            let mut row_ptr = dest;

            for (col, &src_word) in line.iter().enumerate() {
                let b0 = framebuffer[row_ptr];
                let b1 = framebuffer[row_ptr + 1];
                let mut dst_word = u16::from_le_bytes([b0, b1]);

                background[b_offset + col] = dst_word;
                dst_word &= src_word;

                let [o0, o1] = dst_word.to_le_bytes();
                framebuffer[row_ptr] = o0;
                framebuffer[row_ptr + 1] = o1;

                row_ptr += 2;
            }

            dest ^= PLANE_OFFSET;
            if dest & PLANE_OFFSET == 0 {
                dest += BYTES_PER_LINE;
            }
            debug_assert_eq!(dest & 1, 1);
        }
        if let Some(what) = noted {
            note(gc, start, block_size, sprite, row_stride, background, what);
        }
    }
    gc.set_needs_redraw();
}

/// Tell the framebuffer where the cat or a mouse went. Called with VRAM
/// still locked, so the window never sees the blit without the note.
fn note(
    gc: &CGAEmulator,
    offset: usize,
    width_words: usize,
    sprite: &[u16],
    row_stride: usize,
    background: &[u16],
    what: Noted,
) {
    let rows = background.len() / width_words.max(1);
    let mask = (0..rows)
        .flat_map(|row| &sprite[row * row_stride..row * row_stride + width_words])
        .copied()
        .collect();
    let mask: Vec<u16> = mask;
    // An AND-masked blit wrote the background under its mask.
    let written = background
        .iter()
        .zip(&mask)
        .map(|(&bg, &m)| bg & m)
        .collect();
    let patch = CatPatch {
        offset,
        width_words,
        rows,
        saved: background.to_vec(),
        mask,
        written,
    };
    match what {
        Noted::Cat(info) => gc.framebuffer_ref().cat_drawn(patch, info),
        Noted::Mouse(info) => gc.framebuffer_ref().mouse_drawn(patch, info),
        Noted::HoleMouse(i, lip) => gc.framebuffer_ref().hole_mouse_drawn(patch, i, lip),
        Noted::Eating(eating) => gc.framebuffer_ref().eating_drawn(patch, eating),
    }
}

/// CS:1723:2D70 — “blit_cat” using a slot id
pub(crate) fn blit_cat_slot(
    dest: MemoryReference, // Slot with appropriate BlockDesc
    src_words_offset: usize,
    desc: BlockDesc,
) {
    let src = ds().words_at(src_words_offset);
    let bank = slots_mut();
    let block_count = desc.height();
    let block_len = desc.width();
    let stride = desc.stride();
    let dest_slice = writable(bank, dest, block_count * block_len);

    for b in 0..block_count {
        // Destination grows contiguously: DI advanced by CL words each row
        let dst_start = b * block_len;
        let dst_end = dst_start + block_len;
        let src_start = b * stride;
        let src_end = src_start + block_len;

        dest_slice[dst_start..dst_end].copy_from_slice(&src[src_start..src_end]);
    }
}

#[inline]
pub(crate) fn save_bg_and_blit(gc: &mut CGAEmulator, cat: &mut Cat, no_bg_avail: &mut bool) {
    debug!("save_bg_and_blit");
    *no_bg_avail = false;

    cat.back_buffer_desc = cat.sprite.desc();
    debug!("Back buffer desc: {:?}", cat.back_buffer_desc);

    let backbuf = cat.back_buffer.with_desc(cat.back_buffer_desc);

    let info = cat.modern_info();
    plot_the_cat(gc, cat.cur_offset, backbuf, cat.sprite, info);
}

/// Copy a VRAM window into a registered back buffer slot.
pub(crate) fn save_background_slot(
    gc: &mut CGAEmulator,
    slot: &MemoryReference,
    desc: BlockDesc,
    src_words_offset: usize,
) {
    let slot_id = match slot {
        MemoryReference::Slot { slot, .. } => slot,
        _ => panic!("save_background_slot requires a slot reference"),
    };
    let bank = slots_mut();
    let idx = slot_id.as_usize();
    let valid_idx = if idx < bank.slots.len() { idx } else { 0 };
    let buffer = bank
        .slots
        .get_mut(valid_idx)
        .expect("back buffer slot missing");

    debug!(
        "Saving background slot. Buffer size (words): {}  Requested (words): {}. src_words offset: {:X}",
        buffer.len(),
        desc.width() * desc.height(),
        src_words_offset,
    );
    memcpy_from_vmem(
        gc,
        buffer,
        src_words_offset,
        desc.height() as u32,
        desc.width(),
    );
}

/// Restore a back buffer slot into VRAM.
pub(crate) fn restore_background_slot(
    gc: &mut CGAEmulator,
    slot: &MemoryReference,
    desc: BlockDesc,
    dest_offset: usize,
) {
    let slot_id = match slot {
        MemoryReference::Slot { slot, .. } => slot,
        _ => panic!("restore_background_slot requires a slot reference"),
    };
    trace!("restore_background_slot: {desc:?}");
    let bank = slots_mut();
    let idx = slot_id.as_usize();

    assert!(idx < bank.slots.len());

    let buffer = bank.slots.get_mut(idx).expect("back buffer slot missing");
    debug!(
        "Restoring background slot. Buffer size (words): {}  Requested (words): {}. Desst offset: {:X}",
        buffer.len(),
        desc.width() * desc.height(),
        dest_offset,
    );
    memcpy_to_vmem(gc, dest_offset, buffer, desc.height() as u32, desc.width());
}

// Copies block_size words from vmem
// CS:2dca
pub(crate) fn memcpy_from_vmem(
    gc: &mut CGAEmulator,
    dest: &mut [u16],
    src_words: usize, // byte offset in CGA VRAM (like SI in asm)
    block_count: u32, // CH
    block_len: usize, // CL (words per row)
) {
    if src_words & 1 != 0 {
        // Misaligned: copy row bytes into dest words manually.
        let fb = gc.get_framebuffer();
        let mut src_ptr = src_words;

        for b in 0..(block_count as usize) {
            let dst_start = b * block_len;
            for i in 0..block_len {
                let b0 = fb[src_ptr + i * 2];
                let b1 = fb[src_ptr + i * 2 + 1];
                dest[dst_start + i] = u16::from_le_bytes([b0, b1]);
            }

            src_ptr ^= PLANE_OFFSET;
            if (src_ptr & PLANE_OFFSET) == 0 {
                src_ptr += BYTES_PER_LINE;
            }
        }
        return;
    }

    let mut src_words = src_words / 2;

    let plane_off_words = PLANE_OFFSET / 2; // plane offset in bytes -> words
    let words_per_line = BYTES_PER_LINE / 2; // bytes per line -> words per line

    let fb = gc.get_framebuffer_u16();

    for b in 0..(block_count as usize) {
        // Destination grows contiguously: DI advanced by CL words each row
        let dst_start = b * block_len;
        let dst_end = dst_start + block_len;

        // REP MOVSW: copy CL *words* from DS:SI to ES:DI (forward)
        dest[dst_start..dst_end].copy_from_slice(&fb[src_words..src_words + block_len]);

        trace!("Source: {src_words} {block_len}");
        src_words ^= plane_off_words;
        if (src_words & plane_off_words) == 0 {
            src_words += words_per_line;
        }
    }
}

pub(crate) fn memcpy_to_vmem(
    gc: &mut CGAEmulator,
    dest_offset: usize, // byte offset in CGA VRAM (like DI in asm)
    src_words: &[u16],  // rows packed contiguously (block_len words per row)
    block_count: u32,   // CH
    block_len: usize,   // CL (words per row)
) {
    if dest_offset & 1 != 0 {
        // Misaligned: copy byte-wise to emulate unaligned word stores.
        let row_bytes = block_len * 2;
        let src_bytes = cast_slice(src_words);
        let mut dest = dest_offset;
        let mut fb = gc.get_framebuffer_mut();

        for b in 0..(block_count as usize) {
            let src_start = b * row_bytes;
            let src_end = src_start + row_bytes;
            fb[dest..dest + row_bytes].copy_from_slice(&src_bytes[src_start..src_end]);

            trace!("Dest (byte): {dest} {row_bytes}");
            dest ^= PLANE_OFFSET;
            if (dest & PLANE_OFFSET) == 0 {
                dest += BYTES_PER_LINE;
            }
        }
        return;
    }

    let mut dst_words = dest_offset / 2;

    let plane_off_words = PLANE_OFFSET / 2; // plane offset in bytes -> words
    let words_per_line = BYTES_PER_LINE / 2; // bytes per line -> words per line

    let mut fb = gc.get_framebuffer_u16_mut();

    for b in 0..(block_count as usize) {
        // src_words grows contiguously: b-th row starts at b*block_len
        let src_start = b * block_len;
        let src_end = src_start + block_len;

        // Mirror the same addressing pattern used when reading:
        // write CL *words* to ES:DI, then hop to the paired plane row
        fb[dst_words..dst_words + block_len].copy_from_slice(&src_words[src_start..src_end]);

        // Toggle plane; when returning to plane 0, advance to next visible scanline
        trace!("Dest: {dst_words} {block_len}");
        dst_words ^= plane_off_words;
        if (dst_words & plane_off_words) == 0 {
            dst_words += words_per_line;
        }
    }
}

/// Copy a `MemoryReference` block into CGA VRAM using its block geometry.
pub(crate) fn memcpy_to_vmem_ref(
    gc: &mut CGAEmulator,
    dest_offset: usize,
    src_words: MemoryReference,
) {
    let desc = src_words.desc();
    let block_len = desc.width();
    let block_count = desc.height() as u32;
    let expected_len = block_len * (block_count as usize);

    match src_words {
        MemoryReference::MemoryDump(data) => {
            let slice = ds().words(data.addr().into(), expected_len);
            memcpy_to_vmem(gc, dest_offset, slice, block_count, block_len);
        }
        MemoryReference::Slot {
            slot, offset_words, ..
        } => {
            let bank = slots();
            let idx = slot.as_usize();
            let slot = bank
                .slots
                .get(idx)
                .unwrap_or_else(|| bank.slots.first().expect("global slot missing"));
            let start = offset_words as usize;
            let end = start + expected_len;
            debug_assert!(slot.len() >= end);
            memcpy_to_vmem(gc, dest_offset, &slot[start..end], block_count, block_len);
        }
    }
}

fn blit_from_words(
    gc: &mut CGAEmulator,
    destination: usize,
    sprite: &[u16],
    start_words: usize,
    block_count: usize,
    word_len: usize,
) -> usize {
    let mut framebuffer = gc.get_framebuffer_mut();
    let mut src_words = start_words;
    let mut destination = destination;
    let row_bytes = word_len * 2;

    trace!(
        "BitBltBlocks: Destination: {}, src_words: {}, Blocks: {}, BlockSize: {}",
        destination, src_words, block_count, row_bytes,
    );

    for _ in 0..block_count {
        let word_slice = &sprite[src_words..src_words + word_len];
        let byte_slice = cast_slice(word_slice);

        framebuffer[destination..destination + row_bytes].copy_from_slice(byte_slice);

        src_words += word_len;

        destination ^= PLANE_OFFSET;
        if destination & PLANE_OFFSET == 0 {
            destination += BYTES_PER_LINE;
        }
    }

    row_bytes * block_count
}

pub(crate) fn bitblt_blocks(
    gc: &mut CGAEmulator,
    destination: usize,
    src_words: &MemoryReference,
) -> usize {
    let desc = src_words.desc();
    let block_count = desc.height();
    let word_len = desc.width();
    let result = match src_words {
        MemoryReference::MemoryDump(data) => {
            let sprite = ds().words_at(data.addr().into());
            blit_from_words(gc, destination, sprite, 0, block_count, word_len)
        }
        MemoryReference::Slot {
            slot, offset_words, ..
        } => {
            let start = *offset_words as usize;
            let total_words = block_count * word_len;
            let bank = slots();
            let idx = slot.as_usize();
            let buffer = bank
                .slots
                .get(idx)
                .unwrap_or_else(|| bank.slots.first().expect("global slot missing"));
            let end = start + total_words;
            debug_assert!(buffer.len() >= end);
            blit_from_words(gc, destination, buffer, start, block_count, word_len)
        }
    };

    gc.set_needs_redraw();
    result
}

/// CS:2B24 — plot every sprite of a sprite list at `dest_offset`.
///
/// A list is `width_bytes, height` followed by `(source, dest)` word pairs up to
/// 0xFFFF. Rows are `width_bytes` long in both the source and VRAM; widths can be
/// odd, so this copies bytes (MOVSB) rather than words.
pub fn bitblt_indirect(gc: &mut CGAEmulator, dest_offset: usize, src_words_offset: usize) {
    let reference = MemoryReference::MemoryDump(MemoryBlock::new(
        src_words_offset as u16,
        BlockDesc::default(),
    ));
    let sprites = SpriteMappingIter::from_reference(reference)
        .expect("Failed to create sprite: invalid offset: {offset}");
    let data = ds();

    {
        let mut framebuffer = gc.get_framebuffer_mut();
        for SpriteMapping {
            source,
            dest,
            width_bytes,
            height,
        } in sprites
        {
            let mut src = source.addr();
            let mut dst = dest_offset + dest;
            for _ in 0..height {
                framebuffer[dst..dst + width_bytes].copy_from_slice(&data[src..src + width_bytes]);
                src += width_bytes;
                dst ^= PLANE_OFFSET;
                if dst & PLANE_OFFSET == 0 {
                    dst += BYTES_PER_LINE;
                }
            }
        }
    }
    gc.set_needs_redraw();
}

/// - `video_offset`: starting CGA byte offset
/// - `background`: slot used to save the original background
/// - `pattern`: pattern words used for blending
///
/// For each word in the window:
///  1) read background from VRAM and save it to the save-under buffer
///  2) read overlay word from asset memory
///  3) build a dither-ish mask using a small feedback-xor generator
///  4) output = (background & mask) | overlay_original
///  5) step VRAM address in CGA's interleaved pattern (toggle plane, step row)
// CS:2CCC
pub(crate) fn blit_masked_blend(
    gc: &mut CGAEmulator,
    dest: usize,
    background: MemoryReference,
    pattern: MemoryReference,
) {
    masked_blend(gc, dest, background, pattern, None);
}

/// What a [`blit_masked_blend`] drew, for the modern look, which draws its
/// own in its place.
pub(crate) enum Blended {
    Dog(crate::scene::WalkingDog),
    Arrow(crate::scene::FlyingArrow),
}

/// [`blit_masked_blend`], noting the blit as `what` for the modern look.
pub(crate) fn blit_masked_blend_noted(
    gc: &mut CGAEmulator,
    dest: usize,
    background: MemoryReference,
    pattern: MemoryReference,
    what: Blended,
) {
    masked_blend(gc, dest, background, pattern, Some(what));
}

fn masked_blend(
    gc: &mut CGAEmulator,
    dest: usize,
    background: MemoryReference,
    pattern: MemoryReference,
    noted: Option<Blended>,
) {
    let start = dest;
    let mut written = Vec::new();
    let mut framebuffer = gc.get_framebuffer_mut();

    let rows = pattern.height();
    let words_per_row = pattern.width();
    let total_words = rows * words_per_row;
    let mut dest = dest;

    {
        let bank = slots_mut();
        let mut word_index = 0usize;
        let mut _pattern_buf: Option<Vec<u16>>;
        let pattern_slice: &[u16] = match readonly(bank, pattern, total_words) {
            ReadSlice::Static(s) => {
                _pattern_buf = None;
                s
            }
            ReadSlice::Owned(v) => {
                _pattern_buf = Some(v);
                _pattern_buf.as_deref().unwrap()
            }
        };
        let background_slice = writable(bank, background, total_words);

        for _row in 0..rows {
            for _col in 0..words_per_row {
                // Read background word from CGA
                let b0 = framebuffer[dest];
                let b1 = framebuffer[dest + 1];
                let background_word = u16::from_le_bytes([b0, b1]);

                // Save original background
                background_slice[word_index] = background_word;

                // Load pattern word
                let pattern_word = pattern_slice[word_index];
                let mut mixed_word = pattern_word;

                // Pseudo-random noise used to expand bits
                let mut noise_state: u16 = 0x30C0;

                loop {
                    let low_mask = (noise_state & 0x00FF) as u8;
                    let high_mask = (noise_state >> 8) as u8;

                    let mut low_byte = (mixed_word & 0x00FF) as u8;
                    let mut high_byte = (mixed_word >> 8) as u8;

                    if (low_mask & high_byte) == 0 {
                        high_byte |= low_mask;
                    }
                    if (high_mask & high_byte) == 0 {
                        high_byte |= high_mask;
                    }
                    if (low_mask & low_byte) == 0 {
                        low_byte |= low_mask;
                    }
                    if (high_mask & low_byte) == 0 {
                        low_byte |= high_mask;
                    }

                    mixed_word = u16::from_le_bytes([low_byte, high_byte]);

                    noise_state ^= 0x33CC;

                    if ((noise_state >> 8) & 0x0003) == 0 {
                        break;
                    }
                }

                // Final blend: (expanded pattern & background) | original pattern
                mixed_word &= background_word;
                mixed_word |= pattern_word;

                let [o0, o1] = mixed_word.to_le_bytes();
                framebuffer[dest] = o0;
                framebuffer[dest + 1] = o1;
                if noted.is_some() {
                    written.push(mixed_word);
                }

                dest += 2;
                word_index += 1;
            }

            dest -= 2 * words_per_row;
            dest ^= PLANE_OFFSET;
            if (dest & PLANE_OFFSET) == 0 {
                dest += BYTES_PER_LINE;
            }
        }
        if let Some(what) = noted {
            // Noted with VRAM still locked, as the cat's blits are. The
            // sprite's pixels: those its blit changed.
            let saved = background_slice[..total_words].to_vec();
            let mask = saved
                .iter()
                .zip(&written)
                .map(|(&bg, &w)| {
                    let changed = bg ^ w;
                    let changed = (changed | (changed >> 1)) & 0x5555;
                    !(changed | (changed << 1))
                })
                .collect();
            let patch = CatPatch {
                offset: start,
                width_words: words_per_row,
                rows,
                saved,
                mask,
                written,
            };
            match what {
                Blended::Dog(dog) => gc.framebuffer_ref().dog_drawn(patch, dog),
                Blended::Arrow(arrow) => gc.framebuffer_ref().arrow_drawn(patch, arrow),
            }
        }
    }
}

#[inline]
pub(crate) fn blit_screen_element(gc: &mut CGAEmulator, elem: &ScreenElement) {
    bitblt_blocks(gc, elem.screen_offset, &elem.source);
}

#[inline]
pub fn memcpy_sprite_to_vmem(gc: &mut CGAEmulator, dest: usize, src_words: usize, byte_len: usize) {
    let framebuffer = &mut gc.get_framebuffer_mut();

    framebuffer[dest..dest + byte_len].copy_from_slice(&ds()[src_words..src_words + byte_len]);
}

#[inline]
pub fn memcpy_vmem_to_vmem(gc: &mut CGAEmulator, dst: usize, src: usize, len_bytes: usize) {
    let mut framebuffer = gc.get_framebuffer_mut();

    assert!(
        (src + len_bytes) <= MID_PLANE_0
            || ((src + len_bytes) <= MID_PLANE_1 && src >= MID_PLANE_0)
    );
    assert!(
        (dst + len_bytes) <= MID_PLANE_0
            || ((dst + len_bytes) <= MID_PLANE_1 && dst >= MID_PLANE_0)
    );

    framebuffer.copy_within(src..src + len_bytes, dst);
}

#[inline]
pub fn set_word(gc: &mut CGAEmulator, offset: usize, value: u16) {
    let mut framebuffer = gc.get_framebuffer_mut();

    if offset & 1 != 0 {
        framebuffer[offset] = (value & 0xFF) as u8;
        framebuffer[offset + 1] = ((value >> 8) & 0xFF) as u8;
    } else {
        let u16_buf = bytemuck::cast_mut::<u8, u16>(&mut framebuffer[offset]);

        *u16_buf = value;
    }
}

pub fn fill_linear_w(gc: &mut CGAEmulator, offset: usize, word_len: usize, value: u16) {
    let mut framebuffer = gc.get_framebuffer_mut();

    let (offset, byte_len) = if offset & 1 != 0 {
        let low_byte = (value & 0xFF) as u8;
        let hi_byte = ((value >> 8) & 0xFF) as u8;

        let last_byte_idx = word_len * 2 - 1;
        framebuffer[offset] = low_byte;
        framebuffer[offset + last_byte_idx] = hi_byte;

        (offset + 1, last_byte_idx - 1)
    } else {
        (offset, word_len * 2)
    };

    assert_eq!(offset & 1, 0);
    assert!(offset + byte_len < framebuffer.len());

    let u8_buf = &mut framebuffer[offset..offset + byte_len];
    let u16_buf = bytemuck::cast_slice_mut::<u8, u16>(u8_buf);
    u16_buf.fill(value);

    gc.set_needs_redraw();
}
