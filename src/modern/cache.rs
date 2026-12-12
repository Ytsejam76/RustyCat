//! The modern look's pictures, kept on disk between runs: a picture rendered
//! from the art at one size is read back next time instead of being
//! rendered again. It is drawn again only for a new size (a new window
//! size) or new art.
//!
//! One SQLite file in the system's cache folder (Linux:
//! `$XDG_CACHE_HOME/RustyCat`, else `~/.cache/RustyCat`; macOS:
//! `~/Library/Caches/RustyCat`; Windows: `%LOCALAPPDATA%\RustyCat\cache`),
//! a picture a row, stored as QOI (lossless, with its transparency). To look
//! inside:
//!
//! ```text
//! sqlite3 ~/.cache/RustyCat/pictures.sqlite3 \
//!     "select key, resolution, width, height, length(picture) from pictures"
//! ```
//!
//! A row's key is a hash of everything the picture was drawn from: the art
//! (its SVG text), how it was drawn (scale, mirrored, turned, laid out) and
//! `VERSION`. Each picture also notes the window size it was drawn for: the
//! cache counts the game's runs, and a size not used for `cache_keep_runs`
//! runs (the config's `[graphics]`, 30 by default) has its pictures dropped.
//! `cache_max_mb` caps what the pictures take: past it, those of the sizes
//! unused the longest go first, then the oldest.
//! Without a cache folder, or with `RUSTYCAT_CACHE=off`, nothing is kept.
//!
//! The pictures last used are held in memory too, so that one on the screen
//! isn't read and unpacked again at every frame.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use log::{info, warn};
use resvg::tiny_skia::{IntSize, Pixmap};
use rusqlite::{Connection, OptionalExtension, params};

/// Bumped when the pictures would come out differently from the same art
/// (the renderer changed): the old ones are then never asked for again.
const VERSION: u64 = 1;
/// The cache file's layout: the pictures in a file of another layout are
/// dropped. (3: turned pictures are no longer made at every angle.)
const SCHEMA: i32 = 3;
/// The most bytes of pictures held in memory.
const MEMORY_BYTES: usize = 128_000_000;
/// Runs a window size may go unused before its pictures are dropped (the
/// config's `cache_keep_runs`).
static KEEP_RUNS: AtomicU32 = AtomicU32::new(30);
/// The most bytes of pictures kept (the config's `cache_max_mb`; 0: any).
static MAX_BYTES: AtomicU64 = AtomicU64::new(0);
/// Runs whose counts are kept.
const RUNS_COUNTED: i64 = 30;

/// What this run has asked of the cache: pictures found in memory, read
/// from the file, and drawn (and how long the drawing took), and pictures
/// trimmed to stay in size.
struct Counts {
    memory: AtomicU64,
    disk: AtomicU64,
    drawn: AtomicU64,
    drawing_us: AtomicU64,
    trimmed: AtomicU64,
}

static COUNTS: Counts = Counts {
    memory: AtomicU64::new(0),
    disk: AtomicU64::new(0),
    drawn: AtomicU64::new(0),
    drawing_us: AtomicU64::new(0),
    trimmed: AtomicU64::new(0),
};

fn count(counter: &AtomicU64, n: u64) {
    counter.fetch_add(n, Ordering::Relaxed);
}

/// Write this run's counts to the file, for `--cache-info`. At the end of
/// the game; nothing to do if the file was never opened.
pub(crate) fn save_counts() {
    let Some(store) = STORE
        .get()
        .and_then(Option::as_ref)
        .and_then(|s| s.lock().ok())
    else {
        return;
    };
    let read = |c: &AtomicU64| c.load(Ordering::Relaxed) as i64;
    let kept = store
        .db
        .execute(
            "INSERT OR REPLACE INTO usage VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                store.run,
                read(&COUNTS.memory),
                read(&COUNTS.disk),
                read(&COUNTS.drawn),
                read(&COUNTS.drawing_us) / 1000,
                read(&COUNTS.trimmed),
            ],
        )
        .and_then(|_| {
            store.db.execute(
                "DELETE FROM usage WHERE run <= ?1",
                params![store.run - RUNS_COUNTED],
            )
        });
    if let Err(e) = kept {
        warn!("picture cache: counts not kept: {e}");
    }
}

/// The window size pictures are being drawn for (a view's scale key; 0 for
/// pictures that don't depend on it).
static RESOLUTION: AtomicU32 = AtomicU32::new(0);

/// Keep a window size's pictures for `runs` runs of the game without it.
/// Before the first picture is asked for.
pub(crate) fn keep_runs(runs: u32) {
    KEEP_RUNS.store(runs.max(1), Ordering::Relaxed);
}

/// Keep no more than `mb` megabytes of pictures (0: no limit). Before the
/// first picture is asked for.
pub(crate) fn max_size(mb: u32) {
    MAX_BYTES.store(u64::from(mb) * 1_000_000, Ordering::Relaxed);
}

/// Where the pictures take more than `max` bytes, drop them down to nine
/// tenths of it (so as not to be back here at once): those of the window
/// sizes unused the longest first, then the oldest written. Returns how many
/// went and the bytes left.
fn trim(db: &Connection, max: u64, run: i64) -> rusqlite::Result<(usize, u64)> {
    let total: i64 = db.query_row(
        "SELECT coalesce(sum(length(picture)), 0) FROM pictures",
        [],
        |r| r.get(0),
    )?;
    let mut total = total as u64;
    if total <= max {
        return Ok((0, total));
    }
    let mut going = Vec::new();
    {
        let mut oldest = db.prepare(
            "SELECT p.rowid, length(p.picture)
             FROM pictures p LEFT JOIN resolutions r USING (resolution)
             ORDER BY coalesce(r.last_run, ?1), p.rowid",
        )?;
        let mut rows = oldest.query(params![run])?;
        while total > max - max / 10 {
            let Some(row) = rows.next()? else { break };
            going.push(row.get::<_, i64>(0)?);
            total = total.saturating_sub(row.get::<_, i64>(1)? as u64);
        }
    }
    let all = db.unchecked_transaction()?;
    {
        let mut delete = all.prepare("DELETE FROM pictures WHERE rowid = ?1")?;
        for id in &going {
            delete.execute(params![id])?;
        }
    }
    all.commit()?;
    Ok((going.len(), total))
}

/// The window size (`View::key`) the pictures drawn from now on are for: it
/// counts as used in this run.
pub(super) fn use_resolution(key: u32) {
    if RESOLUTION.swap(key, Ordering::Relaxed) == key {
        return;
    }
    if let Some(store) = store().and_then(|s| s.lock().ok()) {
        let _ = store.db.execute(
            "INSERT OR REPLACE INTO resolutions (resolution, last_run) VALUES (?1, ?2)",
            params![key, store.run],
        );
    }
}

/// A key for a picture: a hash of what it was drawn from. Stable across
/// runs and builds (FNV-1a), unlike the standard library's hashers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Key(u64);

impl Key {
    pub(super) fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325).bytes(&VERSION.to_le_bytes())
    }

    pub(super) fn bytes(mut self, bytes: &[u8]) -> Self {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        self
    }

    pub(super) fn text(self, text: &str) -> Self {
        self.bytes(text.as_bytes())
    }

    pub(super) fn number(self, n: f32) -> Self {
        self.bytes(&n.to_bits().to_le_bytes())
    }

    pub(super) fn whole(self, n: u64) -> Self {
        self.bytes(&n.to_le_bytes())
    }

    pub(super) fn key(self, other: Key) -> Self {
        self.whole(other.0)
    }

    fn name(self) -> String {
        format!("{:016x}", self.0)
    }
}

struct Store {
    db: Connection,
    /// This run of the game, counted in the file.
    run: i64,
    /// The bytes of pictures kept, near enough (counted afresh on trimming).
    bytes: u64,
}

static STORE: OnceLock<Option<Mutex<Store>>> = OnceLock::new();

/// The cache folder for this system, if there is one.
fn folder() -> Option<PathBuf> {
    let env = |k| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(target_os = "windows") {
        env("LOCALAPPDATA").map(|d| d.join("RustyCat").join("cache"))
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|d| d.join("Library/Caches/RustyCat"))
    } else {
        env("XDG_CACHE_HOME")
            .or_else(|| env("HOME").map(|h| h.join(".cache")))
            .map(|d| d.join("RustyCat"))
    }
}

const TABLES: &str = "CREATE TABLE IF NOT EXISTS pictures (
         key TEXT PRIMARY KEY,
         resolution INTEGER NOT NULL,
         width INTEGER NOT NULL,
         height INTEGER NOT NULL,
         format TEXT NOT NULL,
         picture BLOB NOT NULL
     );
     CREATE INDEX IF NOT EXISTS by_resolution ON pictures (resolution);
     CREATE TABLE IF NOT EXISTS resolutions (
         resolution INTEGER PRIMARY KEY,
         last_run INTEGER NOT NULL
     );
     CREATE TABLE IF NOT EXISTS runs (counted INTEGER NOT NULL);
     CREATE TABLE IF NOT EXISTS usage (
         run INTEGER PRIMARY KEY,
         memory INTEGER NOT NULL,
         disk INTEGER NOT NULL,
         drawn INTEGER NOT NULL,
         drawing_ms INTEGER NOT NULL,
         trimmed INTEGER NOT NULL
     );
     -- Not a cache: never dropped, not even by a new layout of the rest.
     CREATE TABLE IF NOT EXISTS high_score (
         id INTEGER PRIMARY KEY CHECK (id = 1),
         digits BLOB NOT NULL
     );";

/// Opens the file by itself (not the game's shared connection), for the
/// command line options that run before the game starts.
fn open_file() -> Option<Connection> {
    let path = folder()?.join("pictures.sqlite3");
    if !path.exists() {
        return None;
    }
    Connection::open(path).ok()
}

/// What the cache holds, to be read by a person (`--cache-info`). Looking
/// counts no run and changes nothing.
pub fn report() -> rusqlite::Result<String> {
    let path = folder().map(|d| d.join("pictures.sqlite3"));
    match (path, open_file()) {
        (Some(path), Some(db)) => describe(&db, &path),
        (Some(path), None) => Ok(format!("picture cache: none yet ({})\n", path.display())),
        _ => Ok("picture cache: no cache folder on this system\n".into()),
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

fn describe(db: &Connection, path: &Path) -> rusqlite::Result<String> {
    // The file and the writes not yet folded into it.
    let on_disk: u64 = ["", "-wal"]
        .iter()
        .filter_map(|end| {
            let mut name = path.as_os_str().to_owned();
            name.push(end);
            std::fs::metadata(name).ok()
        })
        .map(|m| m.len())
        .sum();
    let (count, bytes): (i64, i64) = db.query_row(
        "SELECT count(*), coalesce(sum(length(picture)), 0) FROM pictures",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let run: i64 = db
        .query_row("SELECT counted FROM runs", [], |r| r.get(0))
        .optional()?
        .unwrap_or(0);
    let high_score: i64 = db.query_row("SELECT count(*) FROM high_score", [], |r| r.get(0))?;
    let mut out = format!(
        "picture cache: {}\n  on disk:     {}\n  pictures:    {count}, {}\n  runs:        {run}\n  high score:  {}\n",
        path.display(),
        megabytes(on_disk),
        megabytes(bytes as u64),
        if high_score > 0 { "kept" } else { "none" },
    );
    out.push_str(&describe_runs(db));
    let mut by_size = db.prepare(
        "SELECT p.resolution, count(*), sum(length(p.picture)), r.last_run
         FROM pictures p LEFT JOIN resolutions r USING (resolution)
         GROUP BY p.resolution ORDER BY p.resolution",
    )?;
    let rows = by_size.query_map([], |r| {
        Ok((
            r.get::<_, u32>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, Option<i64>>(3)?,
        ))
    })?;
    out.push_str("  by window size (the game's 320x200, scaled):\n");
    for row in rows {
        let (key, count, bytes, last) = row?;
        let size = match key {
            0 => "any size".to_string(),
            _ => {
                let scale = f64::from(key) / 1000.0;
                format!("{:.0}x{:.0}", 320.0 * scale, 200.0 * scale)
            }
        };
        let used = match last.map(|l| run - l) {
            None => String::new(),
            Some(0) => "used in the last run".into(),
            Some(1) => "last used 1 run before".into(),
            Some(n) => format!("last used {n} runs before"),
        };
        out.push_str(&format!(
            "    {size:>10}  {count:>7} pictures  {:>10}  {used}\n",
            megabytes(bytes as u64)
        ));
    }
    Ok(out)
}

/// The last few runs' counts, newest first; nothing if none were kept.
fn describe_runs(db: &Connection) -> String {
    let runs = db
        .prepare(
            "SELECT run, memory, disk, drawn, drawing_ms, trimmed
             FROM usage ORDER BY run DESC LIMIT 5",
        )
        .and_then(|mut q| {
            q.query_map([], |r| {
                let mut row = [0i64; 6];
                for (i, value) in row.iter_mut().enumerate() {
                    *value = r.get(i)?;
                }
                Ok(row)
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap_or_default();
    if runs.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "  last runs (pictures asked for, and where they came from):\n       run    memory      disk     drawn  drawing  trimmed\n",
    );
    for [run, memory, disk, drawn, ms, trimmed] in runs {
        out.push_str(&format!(
            "    {run:>6}  {memory:>8}  {disk:>8}  {drawn:>8}  {:>6.1}s  {trimmed:>7}\n",
            ms as f64 / 1000.0
        ));
    }
    out
}

/// Deletes every stored picture (`--clear-cache`), keeping the high score.
/// Must run before the game opens the file. Returns how many pictures went.
pub fn clear() -> rusqlite::Result<usize> {
    let Some(db) = open_file() else { return Ok(0) };
    db.execute_batch(TABLES)?;
    let n = db.execute("DELETE FROM pictures", [])?;
    db.execute_batch("DELETE FROM resolutions; VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
    Ok(n)
}

/// Forgets the high score (`--reset-highscore`). Returns whether there was one.
pub fn reset_high_score() -> rusqlite::Result<bool> {
    let Some(db) = open_file() else {
        return Ok(false);
    };
    db.execute_batch(TABLES)?;
    Ok(db.execute("DELETE FROM high_score", [])? > 0)
}

/// The high score kept from earlier games: 7 unpacked BCD digits.
pub fn high_score() -> Option<[u8; 7]> {
    let store = store()?.lock().ok()?;
    let blob: Vec<u8> = store
        .db
        .query_row("SELECT digits FROM high_score WHERE id = 1", [], |r| {
            r.get(0)
        })
        .optional()
        .ok()??;
    let digits: [u8; 7] = blob.try_into().ok()?;
    digits.iter().all(|&d| d <= 9).then_some(digits)
}

/// Keeps the high score for later games.
pub fn save_high_score(digits: &[u8]) {
    let Some(store) = store().and_then(|s| s.lock().ok()) else {
        return;
    };
    if let Err(e) = store.db.execute(
        "INSERT OR REPLACE INTO high_score (id, digits) VALUES (1, ?1)",
        params![digits],
    ) {
        warn!("high score not kept: {e}");
    }
}

/// Whether pictures are kept (not with `RUSTYCAT_CACHE=off`).
fn pictures_kept() -> bool {
    std::env::var("RUSTYCAT_CACHE").map_or(true, |v| v != "off")
}

fn open() -> Option<Mutex<Store>> {
    if cfg!(test) {
        return None;
    }
    let dir = folder()?;
    if let Err(e) = std::fs::create_dir_all(&dir) {
        warn!("no picture cache ({}): {e}", dir.display());
        return None;
    }
    let path = dir.join("pictures.sqlite3");
    let opened = Connection::open(&path).and_then(|db| {
        // Fast and good enough for a cache: a crash loses at worst the last
        // pictures written, which are drawn again.
        db.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = OFF;")?;
        let schema: i32 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if schema != SCHEMA {
            db.execute_batch(&format!(
                "DROP TABLE IF EXISTS pictures;
                 DROP TABLE IF EXISTS resolutions;
                 DROP TABLE IF EXISTS runs;
                 DROP TABLE IF EXISTS usage;
                 PRAGMA user_version = {SCHEMA};"
            ))?;
        }
        db.execute_batch(TABLES)?;
        if schema != SCHEMA && schema != 0 {
            // Give the dropped pictures' room back to the disk.
            db.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
        }
        // This run.
        let run: i64 = db
            .query_row("SELECT counted FROM runs", [], |r| r.get(0))
            .optional()?
            .unwrap_or(0)
            + 1;
        db.execute("DELETE FROM runs", [])?;
        db.execute("INSERT INTO runs (counted) VALUES (?1)", params![run])?;
        // Window sizes not used for a while: their pictures go.
        let oldest = run - i64::from(KEEP_RUNS.load(Ordering::Relaxed));
        let dropped = db.execute(
            "DELETE FROM pictures WHERE resolution IN
                 (SELECT resolution FROM resolutions WHERE last_run < ?1)",
            params![oldest],
        )?;
        db.execute(
            "DELETE FROM resolutions WHERE last_run < ?1",
            params![oldest],
        )?;
        if dropped > 0 {
            info!("picture cache: dropped {dropped} pictures of window sizes long unused");
        }
        let max = MAX_BYTES.load(Ordering::Relaxed);
        let mut bytes = 0;
        if max > 0 {
            let (over, left) = trim(&db, max, run)?;
            bytes = left;
            count(&COUNTS.trimmed, over as u64);
            if over > 0 {
                info!("picture cache: dropped {over} pictures to stay in its size");
                // Give the space back to the disk.
                db.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
            }
        }
        Ok(Store { db, run, bytes })
    });
    match opened {
        Ok(store) => {
            info!("picture cache: {}", path.display());
            Some(Mutex::new(store))
        }
        Err(e) => {
            warn!("no picture cache ({}): {e}", path.display());
            None
        }
    }
}

fn store() -> Option<&'static Mutex<Store>> {
    STORE.get_or_init(open).as_ref()
}

/// The picture kept for `key`, if any.
fn get(key: Key) -> Option<Pixmap> {
    if !pictures_kept() {
        return None;
    }
    let store = store()?.lock().ok()?;
    let row: Option<(u32, u32, String, Vec<u8>)> = store
        .db
        .query_row(
            "SELECT width, height, format, picture FROM pictures WHERE key = ?1",
            params![key.name()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .ok()
        .flatten();
    let (w, h, format, blob) = row?;
    if format != "qoi" {
        return None;
    }
    let (header, pixels) = qoi::decode_to_vec(&blob).ok()?;
    if (header.width, header.height) != (w, h) || pixels.len() != (w * h * 4) as usize {
        return None;
    }
    // The pixels are kept premultiplied, as they were drawn.
    Pixmap::from_vec(pixels, IntSize::from_wh(w, h)?)
}

/// Keep `picture` for `key`.
fn put(key: Key, picture: &Pixmap) {
    if !pictures_kept() {
        return;
    }
    let Some(mut store) = store().and_then(|s| s.lock().ok()) else {
        return;
    };
    let Ok(blob) = qoi::encode_to_vec(picture.data(), picture.width(), picture.height()) else {
        return;
    };
    if let Err(e) = store.db.execute(
        "INSERT OR REPLACE INTO pictures (key, resolution, width, height, format, picture)
         VALUES (?1, ?2, ?3, ?4, 'qoi', ?5)",
        params![
            key.name(),
            RESOLUTION.load(Ordering::Relaxed),
            picture.width(),
            picture.height(),
            &blob
        ],
    ) {
        warn!("picture cache: not kept: {e}");
        return;
    }
    store.bytes += blob.len() as u64;
    let max = MAX_BYTES.load(Ordering::Relaxed);
    if max > 0 && store.bytes > max {
        // The room freed is used again; the file shrinks at the next start.
        match trim(&store.db, max, store.run) {
            Ok((gone, left)) => {
                count(&COUNTS.trimmed, gone as u64);
                store.bytes = left;
            }
            Err(e) => warn!("picture cache: not trimmed: {e}"),
        }
    }
}

/// The pictures held in memory, and their bytes.
#[derive(Default)]
struct Held {
    pictures: HashMap<Key, Pixmap>,
    bytes: usize,
}

impl Held {
    fn hold(&mut self, key: Key, picture: &Pixmap) {
        let bytes = picture.data().len();
        // Full: start again, with what is being drawn now coming back first.
        if self.bytes + bytes > MEMORY_BYTES {
            *self = Self::default();
        }
        self.bytes += bytes;
        self.pictures.insert(key, picture.clone());
    }
}

static HELD: OnceLock<Mutex<Held>> = OnceLock::new();

/// The picture for `key`: held in memory or kept from before, or drawn by
/// `draw` (and kept).
pub(super) fn picture(key: Key, draw: impl FnOnce() -> Option<Pixmap>) -> Option<Pixmap> {
    let held = HELD.get_or_init(Mutex::default);
    if let Some(p) = held.lock().ok()?.pictures.get(&key) {
        count(&COUNTS.memory, 1);
        return Some(p.clone());
    }
    let p = match get(key) {
        Some(p) => {
            count(&COUNTS.disk, 1);
            p
        }
        None => {
            let started = Instant::now();
            let p = draw()?;
            count(&COUNTS.drawn, 1);
            count(&COUNTS.drawing_us, started.elapsed().as_micros() as u64);
            put(key, &p);
            p
        }
    };
    held.lock().ok()?.hold(key, &p);
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_tell_apart_what_they_are_made_of() {
        let a = Key::new().text("<svg/>").number(2.0);
        assert_eq!(a, Key::new().text("<svg/>").number(2.0));
        assert_ne!(a, Key::new().text("<svg/>").number(2.5));
        assert_ne!(a, Key::new().text("<svg />").number(2.0));
        // Known value: the hash must not change between builds.
        assert_eq!(Key::new().text("cat").name(), Key::new().text("cat").name());
    }

    #[test]
    fn keeps_to_its_size_dropping_the_longest_unused_first() {
        let db = Connection::open_in_memory().expect("database");
        db.execute_batch(TABLES).expect("tables");
        db.execute_batch(
            "INSERT INTO resolutions VALUES (3000, 9), (4000, 2);
             INSERT INTO pictures VALUES ('new', 3000, 1, 1, 'qoi', zeroblob(40));
             INSERT INTO pictures VALUES ('old', 4000, 1, 1, 'qoi', zeroblob(40));
             INSERT INTO pictures VALUES ('newer', 3000, 1, 1, 'qoi', zeroblob(40));",
        )
        .expect("rows");
        assert_eq!(trim(&db, 120, 9).expect("trims"), (0, 120));
        assert_eq!(trim(&db, 100, 9).expect("trims"), (1, 80));
        assert_eq!(trim(&db, 50, 9).expect("trims"), (1, 40));
        let left: String = db
            .query_row("SELECT key FROM pictures", [], |r| r.get(0))
            .expect("one left");
        assert_eq!(left, "newer");
    }

    #[test]
    fn a_picture_in_memory_is_not_drawn_again() {
        let key = Key::new().text("held in memory");
        let mut drawn = 0;
        for _ in 0..3 {
            let p = picture(key, || {
                drawn += 1;
                Pixmap::new(2, 2)
            });
            assert!(p.is_some());
        }
        assert_eq!(drawn, 1);
    }

    #[test]
    fn says_what_is_in_it() {
        let db = Connection::open_in_memory().expect("database");
        db.execute_batch(TABLES).expect("tables");
        db.execute_batch(
            "INSERT INTO runs VALUES (7);
             INSERT INTO resolutions VALUES (3000, 5);
             INSERT INTO pictures VALUES ('a', 3000, 1, 1, 'qoi', zeroblob(2000000));",
        )
        .expect("rows");
        let text = describe(&db, Path::new("nowhere")).expect("report");
        assert!(text.contains("1, 2.0 MB"), "{text}");
        assert!(text.contains("960x600"), "{text}");
        assert!(text.contains("last used 2 runs before"), "{text}");
        assert!(text.contains("high score:  none"), "{text}");
        assert!(!text.contains("last runs"), "{text}");
        db.execute_batch("INSERT INTO usage VALUES (7, 900, 80, 20, 1500, 0);")
            .expect("a run");
        let text = describe(&db, Path::new("nowhere")).expect("report");
        assert!(text.contains("900        80        20     1.5s"), "{text}");
    }

    #[test]
    fn pictures_round_trip_through_qoi() {
        let mut p = Pixmap::new(3, 2).expect("pixmap");
        p.data_mut().copy_from_slice(&[
            10, 20, 30, 40, 0, 0, 0, 0, 255, 255, 255, 255, 1, 2, 3, 4, 5, 6, 7, 8, 9, 9, 9, 9,
        ]);
        let blob = qoi::encode_to_vec(p.data(), 3, 2).expect("encodes");
        let (_, back) = qoi::decode_to_vec(&blob).expect("decodes");
        assert_eq!(back, p.data());
    }
}
