# RustyCat

A Rust reimplementation of the old 1984 PC game [Alley Cat](https://en.wikipedia.org/wiki/Alley_Cat_(video_game)), by Bill Williams.


## Game data

RustyCat contains no original game data. Sprites, tables and music are read at
startup from your own copy of the original `cat.exe`. It is looked up, in order:

1. `--exe <path>` on the command line
2. the `game_exe` entry in the config file (`~/.config/RustyCat/config.toml` on Linux)
3. the `RUSTYCAT_EXE` environment variable
4. `cat.exe` in the working directory
5. `cat.exe` next to the RustyCat binary

Only the known release of `cat.exe` is accepted: its data segment is checked against a hash.
Tests that need the game data run only when `cat.exe` is in the crate root, and skip themselves otherwise.
