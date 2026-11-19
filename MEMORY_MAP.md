# Alley Cat – Working MEMORY_MAP (DS = 0x1010)

> **Legend**
> - Addr: DS:offset (hex)
> - Type: `u8`, `u16`, `bool`, `table[...]`
> - “to-verify” marks entries that are likely right but need a second pass.
> - Room enum (DS:0004): 0=MainOutside, 1=FishbowlRoom, 2=FishbowlPool, 3=SpiderLibraryRoom, 4=SwissCheeseRoom, 5=BirdCageRoom, 6=SleepingDogsRoom, 7=CupidLoveRoom.

---

## Core globals (low region)

| Addr | Name                   | Type  | Description                                                                 | Notes |
|:----:|------------------------|-------|------------------------------------------------------------------------------|-------|
| 0004 | `current_room`         | u16   | Current room id (see enum above).                                           |       |
| 0008 | `cur_difficulty_level` | u16   | Difficulty (0..3 masked to 0..2).                                           |       |
| 0031 | `room_init_guard`      | u8    | Room-initialized flag (prevents re-running entry code).                     |       |
| 0410 | `time_of_day_low16`    | u16   | INT 1Ah tick snapshot used when jumping to Cupid/room selection.            | new |
| 0414 | `title_screen_gating_counter` | u16 | Title-loop gating counter; resets on returns; observed 0..8 range.         | new |
| 0418 | `force_cupid_next`     | u8    | If non-zero, next “random” room becomes Cupid (7) and flag is cleared.      | new |
| 0419 | `entered_room_flag`    | u8    | Set when leaving main screen into a room; can be cleared on fishbowl exit.  | new |
| 041B | `return_to_title_now`  | u8    | Global “return to title” request (break out of inner loops).                | new |
| 041C | `startup_config_again` | u8    | Request to show startup config (pause/ESC path also uses).                  | new |

---

## Keyboard / input system

| Addr | Name                        | Type     | Description                                                                      | Notes |
|:----:|-----------------------------|----------|----------------------------------------------------------------------------------|-------|
| 0690 | `crtc_hdisplay_pad`         | u8       | CRTC hdisplay padding used by service keys/PCjr handling.                         | new |
| 0691 | `keypress_counter_snapshot` | u16      | Snapshot of `keypress_counter` for throttling menu input (baseline + 112).       | new |
| 0693 | `keypress_counter`          | u16      | Bumped on **key down** in the ISR; polled everywhere as a “new input” stamp.     |      |
| 0697 | `pc_model_signature`        | u8       | 253 on PCjr; influences input/polling paths and delays.                          | **renamed** (was `frame_skip_toggle`) |
| 0698 | `desired_horiz_dir`         | u8       | Desired horizontal direction (AI/logic writes here).                             | kept |
| 0699 | `desired_vert_dir`          | u8       | Desired vertical direction.                                                      | kept |
| 069A | `joy_bits_latched`          | u8       | Joystick-port snapshot (IN 0x201 & 0x10 path); also reused for keyboard bits.    | new |
| 069C | `pit_counter0_baseline`     | u16      | Baseline PIT counter0 captured during joystick polling.                          | new |
| 069E | `input_trig_bits`           | u8       | Input-trigger flags/bitfield used by anim/blit.                                  | kept |
| 069F | `joy_poll_tick_anchor`      | u16      | INT 1Ah DX snapshot used to pace sync_and_poll_inputs (≥2 ticks).                | new |
| 06A1 | `key_scan_table[22]`        | u8[22]   | Scan codes the game tracks (arrows, diagonals, service keys, etc.).              | kept |
| 06B7 | `key_state_storage[22]`     | u8[22]   | Per entry: bit7 = 1 → released, bit7 = 0 → pressed.                              | kept |
| 069B | `allow_joystick_start`      | u8       | 0=no joystick gate; 1=wait for joystick button release/press for “continue”.     | kept |

---

## Title / startup-config screen (strings, flow & timing)

| Addr | Name                           | Type      | Description                                                                                   | Notes |
|:----:|--------------------------------|-----------|-----------------------------------------------------------------------------------------------|-------|
| 6D8F | `string_offset`                | u16       | Index into title text tables (used by `print_config_string`).                                 | new |
| 6D37 | `title_text_ptr_table`         | table[u16]| SI sources for each line of the config/title screen.                                          | new |
| 6D63 | `title_text_pos_table`         | table[u16]| DH=row / DL=col for each line; loaded into DX before INT 10h AH=02.                           | new |
| 6DF8 | `startup_selected_difficulty`  | u16       | Difficulty chosen on config (“K/H/T/A keys” flow).                                            | new |
| 6DFC | `pause_tick_low`               | u16       | Saved INT 1Ah DX during pause overlay (ESC).                                                  | new |
| 6DFE | `pause_tick_high`              | u16       | Saved INT 1Ah CX during pause overlay (ESC).                                                  | new |
| 6150 | `saved_keypress_counter`       | u16       | Baseline snapshot used by title loop to detect any key.                                       | new |
| 6A93 | `timer_copyright_flip`         | u16       | Tick snapshot; when Δ≥36 (~2s) flip IBM/SynSoft label.                                       | new |
| 6A8B | `timer_0`                      | u16       | Title-loop time anchor (INT 1Ah DX).                                                          | new |
| 6A88 | `timer_minus_0x30`             | u16       | `timer_0 - 48` snapshot used for “earliest exit” window.                                      | new |
| 5320 | `current_divisor_idx`          | u16       | Index into music divisor table for title music callback.                                      | new |
| 5322 | `sound_timer`                  | u16       | Second anchor used by sound/MUSIC callback pacing on title.                                   | new |
| 56DA | `next_sound_time_delta`        | u16       | Time delta threshold for title-loop updates (base + 6 or +72 if timeout).                    | new |

---

## Cat sprite & animation state

| Addr | Name                       | Type   | Description                                                                                 | Notes |
|:----:|----------------------------|--------|---------------------------------------------------------------------------------------------|-------|
| 0551 | `cupid_event_trigger`      | bool   | Cupid room event trigger.                                                                   |       |
| 0552 | `fishbowl_active_flag`     | bool   | Fishbowl/pool “inside” latch used by loops and returns.                                     | name clarified |
| 0554 | `cat_out_of_bounds`        | u16/u8 | OOB/edge-contact flag (accessed as byte and word).                                          |       |
| 055B | `hit_fall_timer`           | u8     | Reaction timer; counts down.                                                                | kept |
| 055C | `cat_air_state`            | u8     | 0=Normal, 1=Flying, 2=Dangling (clotheslines).                                              | kept |
| 055F | `cat_position_offset`      | u16    | Screen DI used by background save/blit.                                                     | kept |
| 0561 | `bg_copy_size`             | u16    | Packed count (rows/words) for background save blocks.                                       | kept |
| 0563 | `saved_cat_offset`         | u16    | Temp of `compute_offset(cat.x,cat.y)`.                                                      | kept |
| 0565 | `cat_sprite_idx`           | u16    | Packed (rows,words) selector for blitter.                                                   | kept |
| 0567 | `cat.yphase_sprite_idx`    | u16    | Default non-fishbowl vertical sprite index.                                                | kept |
| 0569 | `cat.yphase_sprite_ptr`    | u16    | Default non-fishbowl vertical frame pointer.                                               | kept |
| 056B | `walk_phase`               | u8     | Walk phase (index into 12-sprite cycle).                                                    | kept |
| 056E | `cat.horiz_dir`            | u8     | Current horizontal dir (0=still, 1=right, 255=left).                                        | kept/clarified |
| 056F | `prev_horiz_dir`           | u8     | Prior horiz dir for pose transitions.                                                       | kept |
| 0570 | `prev_vert_dir`            | u8     | Prior vert dir for pose transitions.                                                        | kept |
| 0571 | `cat.vert_dir`             | u8     | 0=still, 1=down, 255=up.                                                                    | kept/clarified |
| 0572 | `cat.speed`                | u8     | Horizontal step per tick.                                                                   | kept |
| 0574 | `frame_timer`              | u16    | Horizontal pacing accumulator (16..48 typical).                                             | kept |
| 0576 | `animation_control_flag`   | u8     | Vertical-step weight (>>4) and state gate (0..64).                                          | kept |
| 0579 | `cat.x`                    | u16    | Cat X in pixels.                                                                            | kept |
| 057B | `cat.y`                    | u8     | Cat Y in pixels (0..199).                                                                   | kept |
| 057D | `frame_update_timer`       | u16    | INT 1Ah tick snapshot for per-frame pacing.                                                 | kept |
| 057F | `some_animation_frame`     | u16    | Stashes AX alongside `frame_update_timer`.                                                  | kept |
| 0583 | `no_bg_avail`              | bool   | If set, skip background save.                                                               | kept |
| 0585 | `alt_pose_accum`           | u8     | 2-step accumulator for alt pose seq.                                                        | kept |
| 0587 | `pose_phase_counter`       | u16    | Free-running phase counter.                                                                 | kept |
| 05F1 | `fishbowl_anchor_tick`     | u16    | Timing anchor for fishbowl side-effects.                                                    | renamed |
| 05F3 | `reaction_pose_active`     | bool   | One-shot reaction pose gate (forces pose 16 briefly).                                       | renamed |
| 05F4 | `fishbowl_scroll_anchor_y` | u8     | Y anchor for pool scroll/mask alignment.                                                    | renamed |
| 05F5 | `sfx_tick6`                | u8     | Counts down 6→0 to rate-limit effects in fishbowl.                                          | renamed |
| 05FA | `cat_back_buffer[...]`     | u16[]  | Saved background under cat.                                                                 | kept |

---

## Clotheslines (animation tables & state)

| Addr | Name                             | Type        | Description                                                                 | Notes |
|:----:|----------------------------------|-------------|-----------------------------------------------------------------------------|-------|
| 0523 | `last_dest_off`                  | u16         | Last rendering dest offset (DI) used by clothesline blits.                  | kept |
| 0525 | `clotheslines.anim`              | u8          | Clothesline animation index.                                                | kept |
| 0526 | `clothesline_step[3]`            | u8×3        | Per-line step table (values 3, 0, 3).                                       | kept |
| 0529 | `clothesline_direction[3]`       | i8×3        | Per-line direction table (values 255, 1, 255).                              | kept |
| 052C | `clothesline_offset[3]`          | u8×3        | Per-line X offsets (values 128, 48, 0).                                     | kept |
| 052F | `clotheslines.anim_idx`          | u16         | Animation index used by clothesline prep/animate.                             | kept |
| 0531 | `clothesline.active`             | u8          | Animation delay flag toggled by `clothesline.animate`.                      | kept |
| 0532 | `anim_delay_table[8]`            | u8×8        | Delay values used by clothesline animation pacing.                           | kept |
| 053A | `clothesline_mask_a[3]`          | u8×3        | Mask table values 75, 107, 139.                                             | kept |
| 053D | `clothesline_mask_b[3]`          | u8×3        | Mask table values 46, 78, 110.                                              | kept |
| 0540 | `visibility_mask_temp`           | u8          | Scratch byte used during visibility-bit updates.                            | kept |
| 0541 | `visibility_start_idx[3]`        | u8×3        | Starting visibility byte indices (values 0, 9, 10).                         | kept |
| 04D7 | `clothesline_masks`              | slot[u16×32]| Rope-pattern/mask table (DS:04D7..0517) seeded by `generate_clotheslines`.  | new |

---

## Clotheslines (mice on ropes) – positions, phases, sprites

| Addr | Name                             | Type        | Description                                                                 | Notes |
|:----:|----------------------------------|-------------|-----------------------------------------------------------------------------|-------|
| 1F30 | `mouse.x[3]`                     | u16×3       | Mouse X per line.                                                           | kept |
| 1F36 | `mouse.y[3]`                     | u8×3        | Mouse Y per line (values 0, 32, 64).                                        | kept |
| 1F39 | `mouse.score_val[3]`             | u8×3        | Score values per line (values 9, 7, 5).                                     | kept |
| 1F3C | `mouse.direction[3]`             | i8×3        | Current signed X direction per mouse (255 left, 1 right).                   | kept |
| 1F3F | `mouse.prev_direction[3]`        | i8×3        | Previous direction values.                                                  | kept |
| 1F42 | `mouse.screen_off[3]`            | u16×3       | Cached CGA offsets for each mouse.                                          | kept |
| 1F48 | `mouse.active[3]`                | u8×3        | 0/1 flags that gate mouse updates and restore.                              | kept |
| 1F4B | `mouse.last_draw_dest`           | u16         | Last draw destination offset.                                               | kept |
| 1F4D | `mouse.frame_toggle[3]`          | u8×3        | Frame toggle for walk animation (A/B).                                      | kept |
| 1F50 | `mouse.phase[3]`                 | u8×3        | Phase counters for mouse animation.                                         | kept |
| 1F53 | `mouse.last_tick[3]`             | u16×3       | Last BIOS tick per mouse (pacing).                                          | kept |
| 1F59 | `mouse.mouse_bg_ptrs[3]`         | u16×3       | Pointers to per-mouse save-under buffers.                                   | kept |
| 1F5F | `clothesline_score_sprites_ptrs[3]` | u16×3    | Pointers to score sprites (90/70/50).                                       | kept |
| 1F65 | `clotheslines.last_tick`         | u16         | Last BIOS tick seen for clotheslines update pacing.                         | kept |
| 1F67 | `clotheslines.blit_addr`         | u16         | Scratch blit destination used by mouse/clothesline helpers.                 | kept |
| 1F69 | `clotheslines.step`              | u16         | Current horizontal step used by movement logic.                             | kept |
| 1F6C | `clotheslines.line_idx`          | u16         | Line index updated this tick (0..2, wraps).                                 | kept |

---

## Thrown-object / outside-room (“window throw”) logic

| Addr | Name                       | Type  | Description                                                         | Notes |
|:----:|----------------------------|-------|---------------------------------------------------------------------|-------|
| 1671 | `item.x`                   | u16   | Object anchor X fed to collision probe.                             | kept |
| 1673 | `item.y`                   | u8    | Non-zero when a thrown object is active.                            | kept |
| 1674 | `throw_dir_last_sign`      | i8    | 1/255 last horizontal sign (for SFX/flash).                          | kept |
| 1675 | `throw_fx_started`         | u8    | Guard to start throw impact FX once.                                | kept |
| 17C9 | `throw_sprite_ptrs[4]`     | u16×4 | Sprite pointer table for thrown objects.                            | kept |
| 17D1 | `throw_allowance[4]`       | u16×4 | Packed BlockDesc height|width for thrown objects.                   | kept |
| 17D9 | `throw_drop_bias[4]`       | u8×4  | Per-object drop bias used to decide stop height.                    | kept |
| 17DD | `throw_sprite_src`         | u16   | Source sprite pointer used by thrown object bitblt.                 | kept |
| 17DF | `throw_allowance`          | u16   | Packed BlockDesc height|width selected from `throw_allowance`.      | kept |
| 17E1 | `throw_target_x`           | u16   | Target screen X (destination).                                      | kept |
| 17E3 | `throw_object_size`        | u16   | Packed BlockDesc height|width used by current blit.                 | kept |
| 17E5 | `throw_object_dest`        | u16   | Destination offset for restore/bitblt.                              | kept |
| 17E7 | `throw_screen_off`         | u16   | Cached CGA offset for current object.                               | kept |
| 17E9 | `throw_age`                | u8    | Frame counter for thrown object motion.                             | kept |
| 17EA | `throw_countdown`          | u16   | Countdown for horizontal step size.                                 | kept |
| 17EE | `throw_background`         | slot  | Save-under buffer for thrown object.                                | kept |

---

## White cat (bin pop-up / collision probe)

| Addr | Name                     | Type | Description                                                                    | Notes |
|:----:|--------------------------|------|--------------------------------------------------------------------------------|-------|
| 1D58 | `white_cat.latch`         | u8   | Latch used to gate white-cat activation.                                       | kept |
| 1D59 | `white_cat.counter`       | u8   | Counter for white-cat timing/state progression.                                | kept |
| 1D5A | `white_cat.tick`          | u16  | INT 1Ah tick snapshot for pacing.                                              | kept |
| 1D5C | `white_cat.x`             | u16  | White-cat X coordinate.                                                        | kept |
| 1D5E | `white_cat.probe_band`    | u8   | Collision band/extent.                                                         | kept |
| 1D5F | `white_cat.y`             | u8   | White-cat Y coordinate.                                                        | kept |
| 1D60 | `white_cat.prev_offset`   | u16  | Previous screen offset used for restore.                                       | kept |
| 1D62 | `white_cat.offset`        | u16  | Current screen offset for blit.                                                | kept |
| 1D64 | `white_cat.desc`          | u16  | Packed BlockDesc (height|width) for blit.                                      | kept |
| 1D66 | `white_cat.desc_prev`     | u16  | Previous packed BlockDesc saved for restore.                                   | kept |

---

## After-blit housekeeping (border flash & window grid)

| Addr | Name                         | Type         | Description                                                          | Notes |
|:----:|------------------------------|--------------|----------------------------------------------------------------------|-------|
| 3509 | `housekeep_tick_anchor`      | u16          | INT 1Ah tick captured for pacing the flash loop.                     | kept |
| 3511 | `housekeep_index`            | u16          | Iteration index 0..23 over window/bucket list.                       | kept |
| 351B | `housekeep_any_done`         | u8           | Count/flag that something was processed; influences return CF.       | kept |
| 3447 | `housekeep_x_words[24]`      | table[u16]   | Per-bucket X word offsets (SI = index*2).                            | kept |
| 3477 | `housekeep_y_pixels[24]`     | table[u8]    | Per-bucket baseline Y (DL) used in collision probe.                  | kept |
| 34A7 | `housekeep_done[24]`         | table[u8]    | Per-bucket processed flags; non-zero = skip.                         | kept |
| 3515 | `housekeep_left_extent_lo/hi`| pair[u16]    | Two u16 at 0x3515/0x3517: left/right extents chosen per index range. | kept |
| 3519 | `housekeep_right_extent_lo/hi`| pair[u16]   | See above.                                                           | kept |

---

## Timing & difficulty tables

| Addr | Name                           | Type       | Description                                                                   | Notes |
|:----:|--------------------------------|------------|-------------------------------------------------------------------------------|-------|
| 0589 | `fishbowl_thr1[3]`             | table[u16] | First threshold per difficulty for fishbowl timing.                           | kept |
| 0599 | `fishbowl_thr2[3]`             | table[u16] | Second threshold; when exceeded, set `fishbowl_active_flag`.                  | kept |
| 05A9 | `border_thr_a[3]`              | table[u16] | Border color ramp threshold 1 (non-fishbowl).                                 | kept |
| 05B9 | `border_thr_b[3]`              | table[u16] | Border color ramp threshold 2 (non-fishbowl).                                 | kept |
| 05C9 | `border_thr_c[3]`              | table[u16] | Border color ramp threshold 3 (non-fishbowl).                                 | kept |
| 066C | `max_timer_per_difficulty[3]`  | table[u16] | Cap for `frame_timer >> 3` mapped to `cat_speed`.                             | kept |
| 067C | `max_vert_step_per_diff[3]`    | table[u8]  | Cap for vertical step `(animation_control_flag >> 4)`.                        | kept |

---

## Sound system (PC speaker, title/dog-intro beeps)

**Beep engine state (0x5920..0x592F):**

| Addr | Name                       | Type | Description                                              | Notes |
|:----:|----------------------------|------|----------------------------------------------------------|-------|
| 5920 | `title_beep_hold_counter`  | u8   | Countdown gating for short beeps (title path).          | new |
| 5921 | `beep_tick_last_alt`       | u16  | Tick snapshot used when `title_beep_hold_counter` > 0.  | new |
| 5923 | `beep_next_divisor`        | u16  | Next divisor used during hold (plays on each tick).     | new |
| 5925 | `beep_tick_last`           | u16  | General tick snapshot for periodic beep pacing.         | new |
| 5927 | `beep.bit_cursor`          | u8   | Rolling 1-bit cursor (0x80→…→0x01→0x80).                | new |
| 5928 | `beep.phase_flags`         | u8   | Phase flags that gate updates via mask A.               | new |
| 5929 | `beep.accum`               | u8   | Accumulator; ANDed with mask B to re-enter phase.       | new |
| 592A | `beep_frequency_divisor`   | u16  | Current PIT divisor for the beep tone.                  | new |
| 592C | `beep.sweep_mode`          | u8   | 255=ramp-down; otherwise uses sequence stepping.        | new |
| 592D | `beep.hold_countdown`      | u8   | Small random countdown to reuse primary duration.       | new |
| 592E | `beep.duration_ticks`      | u16  | Duration for current tone (varies per mode/flag).       | new |

**Title/cutscene & dog-intro helpers:**

| Addr | Name                      | Type | Description                                                         | Notes |
|:----:|---------------------------|------|---------------------------------------------------------------------|-------|
| 1C26 | `fishbowl_pitch_table[4]` | u16[4] | Table used when fishbowl is active to derive pitch behavior.      | new |
| 1C30 | `title_music_state`       | u16 | Generic sound state/counter; used as index into 1C26 during fishbowl. | new |
| 5B0A | `dog_intro_mask`          | u16 | Random mask that evolves (+=7 when stride_words is odd).            | new |
| 5B0C | `stride_words`            | u16 | Step that toggles how mask evolves and frequency choice.            | moved from init section |
| 5B0E | `dog_intro_tick_divider`  | u8  | Divider (1 on PCjr, 2 otherwise) controlling update rate.           | new |
| 5B0F | `warmup_ticks`            | u8  | X ticks of warmup before dog-intro tone starts.                     | new |
| 5B10 | `dog_intro_last_tick_dx`  | u16 | Last DX tick seen for dog-intro pacing.                             | new |
| 5B12 | `pitch_mask`              | u16 | Mask narrowed by 0x4B per update, sets base pitch.                  | new |

**Mode tables used by beep engine (SI = mode index 0..3):**

| Addr | Name                    | Type     | Description                                        |
|:----:|-------------------------|----------|----------------------------------------------------|
| 59C2 | `pattern_table`         | u8[...]  | Bit patterns ANDed with `beep.bit_cursor`.         |
| 59FA | `gate_mask_a[4]`        | u8[4]    | Mask A (gates phase flag path).                    |
| 59FC | `gate_mask_b[4]`        | u8[4]    | Mask B (gates accumulator path).                   |
| 59FE | `mode_ptr_offsets[4]`   | u16[4]   | Per-mode offset into `pattern_table`.              |
| 5A02 | `primary_duration[4]`   | u16[4]   | Base duration per mode.                            |
| 5A06 | `alt_duration[4]`       | u16[4]   | Alternate duration used during hold.               |
| 5A0A | `accum_increments[4]`   | u8[4]    | How much to bump `beep.accum` each boundary.       |
| 5A0C | `accum_threshold[4]`    | u8[4]    | Threshold; if random≤threshold → set small hold.   |
| 59BA | `seq_index_3step`       | u16      | 3-step index for sequence; wraps every 6 bytes.    |
| 5A44 | `seq_divisor_table`     | u16[...] | Short loop of divisors; stepped when sweep≠255.    |
| 5A54 | `seq_ptr`               | u16      | Pointer used to index `seq_divisor_table`.         |

---

## Startup/intro & cutscene coordination

| Addr | Name                       | Type | Description                                                                 | Notes |
|:----:|----------------------------|------|-----------------------------------------------------------------------------|-------|
| 1CB8 | `init_flag_any`            | u8   | Generic init/cutscene flag; if non-zero, short-circuits some triggers.       | kept |
| 1CB9 | `transition_steps`         | u16  | Steps derived from distance (DX>>3 in prep).                                 | kept |
| 1CBF | `startup_hold_flag`        | u8   | Intro/hold gating (set during transition prep).                              | kept |
| 1CC0 | `dog_enter_pending`        | u8   | Dog enter flag (sleeping-dogs sequence).                                     | kept |
| 1CC1 | `intro_flag_B`             | u8   | Additional intro/cutscene gating bit B.                                       | kept |
| 1CC4 | `transition_timer_seed`    | u16  | Seed set to 3844 during transition prep for timing.                         | kept |
| 1CC6 | `anchor_x_for_cutscene`     | u16  | Running midpoint/anchor X used by transition.                                | kept |
| 1CC8 | `saved_cat_y_for_cutscene`  | u8   | Latched cat Y entering SleepingDogsRoom.                                     | kept |
| 1CBB | `dog.overlay_src`          | u16  | Source pointer for dog overlay blits; derived from the table at 15C8.        | kept |
| 15C8 | `dog.overlay_src_table`    | u16  | Base table of dog overlay sprite pointers.                                   | kept |

---

## Tables (sprites)

| Addr | Name                 | Type        | Description                                   | Notes |
|:----:|----------------------|-------------|-----------------------------------------------|-------|
| 09A6 | `CAT_SPRITE_OFFSET`  | table[u16]  | Pose code → sprite frame pointer table.       | kept |
| 09C0 | `CAT_SPRITE_INDICES` | table[u16]  | Pose code → (rows,words) packed for blitter.  | kept |
| 0B98 | `sprite_offset_ref`  | u16         | Reference sprite ptr for top-wrap timing.     | to-verify (exact base) |

---

## Misc / other

| Addr | Name                     | Type | Description                                                   | Notes |
|:----:|--------------------------|------|---------------------------------------------------------------|-------|
| 127C | `sound_service_enabled`  | bool | When set, calls service_armed_sound() during state init.      | kept |
| 0515..0524 | `sprite_visibility_bits` | 16×u8 | Sprite state/visibility bits.                               | kept |
| 5888 | `sprite_desc_ptr_tbl`    | ptr tbl | Sprite descriptor pointer table.                           | kept |
| 5908 | `bin_to_sprite_list`     | tbl  | Per-bin index → sprite descriptor list.                       | kept |

---

### Notes on renamed / clarified symbols

- `unknown_uchar8_2` → **`allow_joystick_start`** (069B).
- `frame_skip_toggle` → **`pc_model_signature`** (0697) — used to branch on PCjr behavior.
- `initialize_area_2` → **`reset_room_runtime_state`** (room locals zero; clotheslines too).
- `timer_3_minus_0x30` → **`timer_minus_0x30`** (6A88), paired with `timer_0` (6A8B).
- Startup string tables & cursor pos tables are now named (`6D37`, `6D63`), and the per-string index is `string_offset` (6D8F).
- Added **Sound system** section: mapped the beep engine structure at 0x5920..0x592F, the mode tables around 0x59C2/0x59FA/0x5A0x, the sequence tables at 0x5A44/0x5A54, and dog-intro helpers at 0x5B0A..0x5B12.
