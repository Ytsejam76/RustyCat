# RustyCat

![RustyCat](data/title.png)

RustyCat is a reimplementation in Rust of [Alley Cat](https://en.wikipedia.org/wiki/Alley_Cat_(video_game)),
the 1984 IBM PC game by Bill Williams.

It is not an emulator and not a port of the source code (which was never
released). The game logic has been rewritten routine by routine from a
disassembly of the original program, so it plays like the DOS version, CGA
graphics and PC speaker sound included, while running natively on a modern
system.

## You need the original game

RustyCat **does not include any of the original game's data** and cannot run
without it. Sprites, room layouts, tables and music are read at startup from
your own copy of the original `cat.exe`.

The file is looked up in this order:

1. `--exe <path>` on the command line
2. the `game_exe` entry in the config file
3. the `RUSTYCAT_EXE` environment variable
4. `cat.exe` in the working directory
5. `cat.exe` next to the RustyCat binary

Only the known release of `cat.exe` is accepted: its data segment is checked
against a hash. If none of these works, the window opens with a notice (and the
paths tried are printed), and the game starts by itself once the file is there.

### Embedding the data in your own build

If you'd rather not keep `cat.exe` next to the game, you can build RustyCat
with the data built in. It is taken at compile time from your own copy:

```sh
cargo build --release --features embed-game-data
# or, with cat.exe elsewhere than the crate root:
RUSTYCAT_EXE=/path/to/cat.exe cargo build --release --features embed-game-data
```

The build fails if `cat.exe` is missing or not the known release. The binary
then runs without it; `--exe` or `game_exe` still take precedence when they
point to an existing file.

**A binary built this way contains the original game's data.** It is for your
own use only: don't distribute it. Builds without the feature (the default,
and what CI builds) contain none.

Alley Cat is the property of its respective rights holders. This project is not
affiliated with or endorsed by them; please don't open issues or pull requests
containing the original files or data extracted from them.

## Building and running

You need a recent stable Rust toolchain (edition 2024). On Linux, the audio
backend also needs the ALSA development files (`libasound2-dev` on
Debian/Ubuntu, `alsa-lib-devel` on Fedora).

```sh
cargo run --release -- --exe /path/to/cat.exe
```

`--clear-cache` deletes the modern look's stored pictures before starting
(they are drawn again as needed). The high score lives in the same file but
in a table of its own, which clearing keeps; `--reset-highscore` forgets it.
`--cache-info` prints where the file is, how big it is and what it holds for
each window size and each kind of picture (cats, rooms, alley and so on),
and for the last runs how many pictures came from memory,
from the file, or had to be drawn; then it quits.

## Keys

The keys of the original game:

| Key | Action |
|---|---|
| Arrow keys | Move the cat (↑ jumps) |
| Home, PgUp, End, PgDn | Move diagonally: up-left, up-right, down-left, down-right |
| Numeric keypad | Same as the arrows and diagonals |
| Alt | "Special actions": dive through a hole of the Swiss cheese, eat from a bowl of the sleeping dogs, drop the gift you carry in Cupid's room |
| Y / N | Answer "Do you want to use a joystick?" at startup |
| K / H / T / A | Pick the skill level: Kitten, House Cat, Tomcat, Alley Cat |
| Esc | Pause ("paws mode") |
| Ctrl+S | Sound on/off |
| Ctrl+R | Restart the game |
| Ctrl+M | Back to the difficulty menu (classic look; the modern look starts a new game) |
| Ctrl+Y | Quit |
| Ctrl+9 | Cheat: nine lives |

RustyCat adds a few of its own:

| Key | Action |
|---|---|
| Alt+Enter or Ctrl+Enter | Toggle fullscreen |
| F10 | Switch between the modern and the classic look |
| F1–F7 | Jump straight to scene 1–7 (debugging aid) |
| F8 | Back to the alley |
| F9 | Sprite viewer (←/→ to change page) |
| F11 | Show the bonus screen, then the alley (debugging aid) |

## Configuration

A config file is created with the defaults on first run: on Linux at
`~/.config/RustyCat/config.toml`, elsewhere as `config.toml` in the working
directory.

```toml
fullscreen = false
window_scale = 3
game_exe = "/path/to/cat.exe"   # optional

[music]
enabled = true
backend = "pc_speaker"          # or "midi"
midi_port = 0                   # midi backend only
midi_program = 11               # midi backend only
eel_buzz = "smooth"             # or "original", harsher like the DOS game

[graphics]
look = "modern"                 # or "classic", the original CGA screen
cache_keep_runs = 30            # drop a window size's pictures after this long unused
cache_max_mb = 0                # most the stored pictures may take; 0: no limit
```

The game starts in the look set by `look` (the modern one if it's not set);
F10 switches between the two at any time.

## Status

All of the game is ported:

- the title screen and options
- the alley: fences, bins, windows, clotheslines, mice, the white cats, the dog
  and thrown items
- scene 1, the room with the fishbowl, and scene 2, the fishbowl pool
- scene 3, the library: climb the bookcase to the flower pots, away from the spider
- scene 4, the Swiss cheese: catch the four mice; Alt dives through a hole
- scene 5, the bird cage: push it off the table and catch the bird
- scene 6, the sleeping dogs: empty the bowls with Alt without waking the dogs
- scene 7, Cupid's room: climb to the cat on the top floor; carry the gifts and
  drop them with Alt in the way of the cats on the floors
- the bonus after a won room, and the love scene after Cupid's room

The windows lead to a room picked at random as in the original; winning a room
sends the next window to Cupid's room.

`MEMORY_MAP.md` documents what is known of the original's data segment, and the
source keeps references to the original code addresses (`CS:xxxx`, `DS:xxxx`)
next to each reimplemented routine.

## Tests

`cargo test` runs without the original game. Tests that need its data run only
when `cat.exe` is in the crate root and skip themselves otherwise.

## License

The RustyCat source code is released under the BSD 4-Clause License; see
[LICENSE](LICENSE). The license does not cover the original game or its data.
