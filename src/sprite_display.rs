use std::sync::Arc;

use crate::blitting::{compute_offset, memcpy_to_vmem_ref};
use crate::cga::cga_emu::{BYTES_PER_LINE, CGAEmulator, Framebuffer, HEIGHT, PLANE_SIZE, WIDTH};
use crate::constants::{FENCE_GRAFFITTI, SPRITE_TABLE_BOTTOM, SPRITE_TABLE_TOP};
use crate::screen_elements::*;
use crate::sprite_mapping_iter::SpriteMappingIter;
use crate::types::{BlockDesc, MemoryBlock, MemoryReference};

const SPRITE_MARGIN_X: usize = 8;
const SPRITE_MARGIN_Y: usize = 6;
const GROUP_STACK_GAP: usize = 2;

#[derive(Clone)]
struct SpriteEntry {
    references: Vec<SpriteRef>,
    vertical_stack: bool,
}

#[derive(Clone, Copy)]
enum SpriteRef {
    Direct(MemoryReference),
    Mapping {
        source: MemoryReference,
        width_bytes: usize,
        height: usize,
    },
}

struct SpritePage {
    framebuffer: Vec<u8>,
    mask: Vec<bool>,
}

pub struct SpriteDisplay {
    framebuffer: Arc<Framebuffer>,
    pages: Vec<SpritePage>,
    current_page: usize,
}

impl SpriteDisplay {
    pub fn render() -> Self {
        let pages = render_pages();
        let gc = CGAEmulator::new();
        let fb = gc.framebuffer();

        if let Some(first) = pages.first() {
            let mut writer = fb.get_framebuffer_mut();
            writer.copy_from_slice(&first.framebuffer);
            fb.set_needs_redraw();
        }

        Self {
            framebuffer: fb,
            pages,
            current_page: 0,
        }
    }

    #[inline]
    pub fn framebuffer(&self) -> Arc<Framebuffer> {
        Arc::clone(&self.framebuffer)
    }

    #[inline]
    pub fn mask(&self) -> &[bool] {
        self.pages
            .get(self.current_page)
            .map(|p| p.mask.as_slice())
            .unwrap_or(&[])
    }

    #[inline]
    pub fn next_page(&mut self) {
        if self.pages.is_empty() {
            return;
        }
        self.current_page = (self.current_page + 1) % self.pages.len();
        self.apply_page();
    }

    #[inline]
    pub fn prev_page(&mut self) {
        if self.pages.is_empty() {
            return;
        }
        if self.current_page == 0 {
            self.current_page = self.pages.len() - 1;
        } else {
            self.current_page -= 1;
        }
        self.apply_page();
    }

    fn apply_page(&self) {
        if let Some(page) = self.pages.get(self.current_page) {
            let mut writer = self.framebuffer.get_framebuffer_mut();
            writer.copy_from_slice(&page.framebuffer);
            self.framebuffer.set_needs_redraw();
        }
    }
}

fn plot_all_sprites(gc: &mut CGAEmulator, placements: &[(SpriteEntry, usize, usize)]) {
    for (entry, x, y) in placements.iter().cloned() {
        blit_entry(gc, &entry, x, y);
    }

    gc.set_needs_redraw();
}

fn render_pages() -> Vec<SpritePage> {
    let entries = known_sprites();
    let pages_placements = paginate_entries(entries);

    let mut pages = Vec::new();
    for placements in pages_placements {
        let mut gc = CGAEmulator::new();
        fill_background(&mut gc);
        plot_all_sprites(&mut gc, &placements);

        let framebuffer = gc.get_framebuffer();
        let mask = build_mask(&placements);
        pages.push(SpritePage { framebuffer, mask });
    }

    pages
}

fn known_sprites() -> Vec<SpriteEntry> {
    let mut sprites = Vec::new();

    // Title/copyright screen assets.
    sprites.push(SpriteEntry {
        references: vec![SpriteRef::Direct(SE_TITLE_IBM_PRESENTS.source)],
        vertical_stack: false,
    });

    sprites.push(SpriteEntry {
        references: vec![SpriteRef::Direct(SE_TM_LABEL.source)],
        vertical_stack: false,
    });

    sprites.push(SpriteEntry {
        references: vec![SpriteRef::Direct(SE_BY_LABEL.source)],
        vertical_stack: false,
    });

    sprites.push(SpriteEntry {
        references: vec![SpriteRef::Direct(SE_AUTHOR_BILL_WILLIAMS.source)],
        vertical_stack: false,
    });

    sprites.push(SpriteEntry {
        references: vec![SpriteRef::Direct(SE_COPYRIGHT_STRING.source)],
        vertical_stack: false,
    });

    sprites.push(SpriteEntry {
        references: vec![SpriteRef::Direct(SE_STRING_1984.source)],
        vertical_stack: false,
    });

    for owner in copyright_owners() {
        sprites.push(SpriteEntry {
            references: vec![SpriteRef::Direct(owner.source)],
            vertical_stack: false,
        });
    }

    // Bin parts stacked vertically so they appear as a column.
    sprites.push(SpriteEntry {
        references: vec![
            SpriteRef::Direct(SE_TILE_BIN_CAPS_12_5),
            SpriteRef::Direct(SE_TILE_BIN_MID_8_4),
            SpriteRef::Direct(SE_TILE_BIN_BOTTOM_11_4),
        ],
        vertical_stack: true,
    });

    sprites.push(SpriteEntry {
        references: vec![SpriteRef::Direct(CLOSED_WINDOW)],
        vertical_stack: false,
    });

    for r in SE_DIRT {
        sprites.push(SpriteEntry {
            references: vec![SpriteRef::Direct(r)],
            vertical_stack: false,
        });
    }

    /*
    for r in SE_GRAFFITTI_LETTERS {
        sprites.push(SpriteEntry {
            references: vec![SpriteRef::Direct(r)],
            vertical_stack: false,
        });
    }
    */

    for r in CLOTHESLINES_MOUSE_SPRITES {
        sprites.push(SpriteEntry {
            references: vec![SpriteRef::Direct(r)],
            vertical_stack: false,
        });
    }

    for r in CLOTHESLINES_SCORE_SPRITES {
        sprites.push(SpriteEntry {
            references: vec![SpriteRef::Direct(r)],
            vertical_stack: false,
        });
    }

    for r in RANDOM_CLOTHES {
        sprites.push(SpriteEntry {
            references: vec![SpriteRef::Direct(r)],
            vertical_stack: false,
        });
    }

    sprites.push(SpriteEntry {
        references: vec![SpriteRef::Direct(CLOTHES_PATTERN_WIDE)],
        vertical_stack: false,
    });

    sprites.push(SpriteEntry {
        references: vec![SpriteRef::Direct(CLOTHES_PATTERN_NARROW)],
        vertical_stack: false,
    });

    for r in CAT_STANDING_SPRITES_A {
        sprites.push(SpriteEntry {
            references: vec![SpriteRef::Direct(r)],
            vertical_stack: false,
        });
    }

    for r in CAT_STANDING_SPRITES_B {
        sprites.push(SpriteEntry {
            references: vec![SpriteRef::Direct(r)],
            vertical_stack: false,
        });
    }

    sprites.push(SpriteEntry {
        references: vec![SpriteRef::Direct(BLURRY_CAT)],
        vertical_stack: false,
    });

    sprites.push(SpriteEntry {
        references: vec![SpriteRef::Direct(CAT_INITIAL_SPRITE)],
        vertical_stack: false,
    });

    sprites.push(SpriteEntry {
        references: vec![SpriteRef::Direct(CAT_DOWN_SPRITE)],
        vertical_stack: false,
    });

    for r in CAT_JUMP_SPRITES {
        sprites.push(SpriteEntry {
            references: vec![SpriteRef::Direct(r)],
            vertical_stack: false,
        });
    }

    for r in THROWN_ITEM_SPRITES {
        sprites.push(SpriteEntry {
            references: vec![SpriteRef::Direct(r)],
            vertical_stack: false,
        });
    }

    // Mapping-based sprites (descriptor tables).
    sprites.extend(mapping_entries());

    sprites.push(SpriteEntry {
        references: vec![SpriteRef::Direct(WHITE_CAT_SPRITE)],
        vertical_stack: false,
    });

    for r in LETTER_SPRITES {
        sprites.push(SpriteEntry {
            references: vec![SpriteRef::Direct(r)],
            vertical_stack: false,
        });
    }

    for r in CUPID_SPRITES {
        sprites.push(SpriteEntry {
            references: vec![SpriteRef::Direct(r)],
            vertical_stack: false,
        });
    }

    for r in WHATEVERS {
        sprites.push(SpriteEntry {
            references: vec![SpriteRef::Direct(r)],
            vertical_stack: false,
        });
    }

    sprites
}

fn paginate_entries(entries: Vec<SpriteEntry>) -> Vec<Vec<(SpriteEntry, usize, usize)>> {
    let mut pages = Vec::new();
    let mut current = Vec::new();
    let mut x = 0usize;
    let mut y = 0usize;
    let mut shelf_height = 0usize;

    for entry in entries {
        let (width_px, height_px) = entry_dimensions(&entry);
        if width_px == 0 || height_px == 0 || width_px > WIDTH || height_px > HEIGHT {
            continue;
        }

        if x + width_px > WIDTH {
            x = 0;
            y += shelf_height + SPRITE_MARGIN_Y;
            shelf_height = 0;
        }

        if y + height_px > HEIGHT {
            if !current.is_empty() {
                pages.push(current);
                current = Vec::new();
            }
            x = 0;
            y = 0;
            shelf_height = 0;
        }

        if y + height_px > HEIGHT {
            continue;
        }

        current.push((entry, x, y));
        x += width_px + SPRITE_MARGIN_X;
        shelf_height = shelf_height.max(height_px);
    }

    if !current.is_empty() {
        pages.push(current);
    }

    pages
}

fn reference_desc(reference: &MemoryReference) -> BlockDesc {
    reference.desc()
}

fn entry_dimensions(entry: &SpriteEntry) -> (usize, usize) {
    let widths = entry
        .references
        .iter()
        .map(|r| {
            let (width_bytes, _) = ref_dimensions(r);
            width_bytes * 4
        })
        .collect::<Vec<_>>();
    let heights = entry
        .references
        .iter()
        .map(|r| ref_dimensions(r).1)
        .collect::<Vec<_>>();

    if widths.is_empty() || heights.is_empty() {
        return (0, 0);
    }

    if entry.vertical_stack {
        let width = *widths.iter().max().unwrap_or(&0);
        let height = heights.iter().sum::<usize>()
            + GROUP_STACK_GAP.saturating_mul(heights.len().saturating_sub(1));
        (width, height)
    } else {
        let width = widths.iter().sum::<usize>()
            + GROUP_STACK_GAP.saturating_mul(widths.len().saturating_sub(1));
        let height = *heights.iter().max().unwrap_or(&0);
        (width, height)
    }
}

fn blit_entry(gc: &mut CGAEmulator, entry: &SpriteEntry, base_x: usize, base_y: usize) {
    let mut x = base_x;
    let mut y = base_y;

    for reference in &entry.references {
        match reference {
            SpriteRef::Direct(_) => {
                let (width_bytes, height) = ref_dimensions(reference);
                let dest = compute_offset(x as u32, y as u32);

                blit_reference(gc, dest, reference);

                let width_pixels = width_bytes * 4;
                if entry.vertical_stack {
                    y += height + GROUP_STACK_GAP;
                } else {
                    x += width_pixels + GROUP_STACK_GAP;
                }
            }
            SpriteRef::Mapping {
                source,
                width_bytes,
                height,
            } => {
                let dest = compute_offset(x as u32, y as u32);
                memcpy_to_vmem_ref(gc, dest, *source);

                let width_pixels = width_bytes * 4;
                if entry.vertical_stack {
                    y += *height + GROUP_STACK_GAP;
                } else {
                    x += width_pixels + GROUP_STACK_GAP;
                }
            }
        }
    }
}

fn blit_reference(gc: &mut CGAEmulator, dest_offset: usize, reference: &SpriteRef) {
    if let SpriteRef::Direct(reference) = reference {
        memcpy_to_vmem_ref(gc, dest_offset, *reference);
    }
}

fn fill_background(gc: &mut CGAEmulator) {
    let mut fb = gc.get_framebuffer_mut();
    fb.fill(0);
    gc.set_needs_redraw();
}

fn build_mask(placements: &[(SpriteEntry, usize, usize)]) -> Vec<bool> {
    let mut mask = vec![false; WIDTH * HEIGHT];
    for (entry, base_x, base_y) in placements {
        let (w, h) = entry_dimensions(entry);
        for dy in 0..h {
            let y = base_y + dy;
            if y >= HEIGHT {
                continue;
            }
            let row_base = y * WIDTH;
            for dx in 0..w {
                let x = base_x + dx;
                if x < WIDTH {
                    mask[row_base + x] = true;
                }
            }
        }
    }
    mask
}

fn ref_dimensions(reference: &SpriteRef) -> (usize, usize) {
    match reference {
        SpriteRef::Direct(r) => {
            let desc = reference_desc(r);
            (desc.width() * 2, desc.height())
        }
        SpriteRef::Mapping {
            width_bytes,
            height,
            ..
        } => (*width_bytes, *height),
    }
}

fn mapping_entries() -> Vec<SpriteEntry> {
    const OFFSETS: [usize; 3] = [
        FENCE_GRAFFITTI as usize,
        SPRITE_TABLE_TOP,
        SPRITE_TABLE_BOTTOM,
    ];

    let mut entries = Vec::new();
    for offset in OFFSETS {
        let reference =
            MemoryReference::MemoryDump(MemoryBlock::new(offset as u16, BlockDesc::default()));
        if let Some(iter) = SpriteMappingIter::from_reference(reference) {
            for mapping in iter {
                entries.push(SpriteEntry {
                    references: vec![SpriteRef::Mapping {
                        source: mapping.source,
                        width_bytes: mapping.width_bytes,
                        height: mapping.height,
                    }],
                    vertical_stack: false,
                });
            }
        }
    }
    entries
}

/// Redraw the sprite display framebuffer onto a pixels surface using a custom RGBA palette.
/// Index 0 is replaced with a pastel background to keep sprites readable.
pub fn redraw_with_custom_bg(fb: &Framebuffer, pixels: &mut pixels::Pixels, sprite_mask: &[bool]) {
    const PALETTE: [[u8; 3]; 4] = [
        [0xA4, 0xDD, 0xED], // custom pastel background (index 0)
        [0x00, 0xAA, 0xAA], // cyan
        [0xAA, 0x00, 0xAA], // magenta
        [0xAA, 0xAA, 0xAA], // white
    ];

    let cga = fb.get_framebuffer();
    let frame = pixels.frame_mut();

    for y in 0..HEIGHT {
        let plane_base = if (y & 1) == 0 { 0 } else { PLANE_SIZE };
        let line_in_plane = y >> 1;
        let row_base = plane_base + line_in_plane * BYTES_PER_LINE;

        for x in 0..WIDTH {
            let byte = cga[row_base + (x >> 2)];
            let shift = ((3 - (x & 3)) << 1) as u8;
            let idx = ((byte >> shift) & 0b11) as usize;

            let [r, g, b] = if sprite_mask.get(y * WIDTH + x).copied().unwrap_or(false) {
                match idx {
                    0 => [0x00, 0x00, 0x00],
                    _ => PALETTE[idx],
                }
            } else {
                PALETTE[idx]
            };
            let o = (y * WIDTH + x) * 4;
            frame[o..o + 4].copy_from_slice(&[r, g, b, 0xFF]);
        }
    }
}
