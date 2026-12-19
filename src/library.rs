use rusqlite::{Connection, Result};
use std::path::PathBuf;

pub struct Library(Connection);
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Effects {
    pub enabled: bool,
    pub normalize: bool,
    pub gains: crate::eq::Gains,
}
#[derive(Debug, PartialEq)]
pub struct Session {
    pub queue: Vec<usize>,
    pub current: Option<usize>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
}
impl Library {
    pub fn new(db: Connection) -> Result<Self> {
        db.execute_batch("CREATE TABLE IF NOT EXISTS songs(path TEXT PRIMARY KEY, liked INTEGER NOT NULL DEFAULT 0);")?;
        db.execute_batch("PRAGMA foreign_keys=ON;
          CREATE TABLE IF NOT EXISTS online_songs(path TEXT PRIMARY KEY REFERENCES songs(path) ON DELETE CASCADE, video TEXT NOT NULL);
          CREATE TABLE IF NOT EXISTS config(key TEXT PRIMARY KEY,value TEXT NOT NULL);
          CREATE TABLE IF NOT EXISTS online_lyrics(path TEXT PRIMARY KEY,lrc TEXT,delay_ms INTEGER NOT NULL DEFAULT 0);
          CREATE TABLE IF NOT EXISTS preferences(key TEXT PRIMARY KEY, value INTEGER NOT NULL);
          CREATE TABLE IF NOT EXISTS effects(id INTEGER PRIMARY KEY CHECK(id=1),enabled INTEGER NOT NULL,normalize INTEGER NOT NULL,gains TEXT NOT NULL);
          CREATE TABLE IF NOT EXISTS playback(id INTEGER PRIMARY KEY CHECK(id=1), current_path TEXT, position_ms INTEGER, duration_ms INTEGER, volume REAL);
          CREATE TABLE IF NOT EXISTS playback_queue(path TEXT UNIQUE NOT NULL);
          CREATE TABLE IF NOT EXISTS recent(path TEXT UNIQUE NOT NULL REFERENCES songs(path) ON DELETE CASCADE);
          CREATE TABLE IF NOT EXISTS lyric_state(path TEXT PRIMARY KEY REFERENCES songs(path) ON DELETE CASCADE, lrc TEXT, delay_ms INTEGER NOT NULL DEFAULT 0);
          CREATE TABLE IF NOT EXISTS playlists(id INTEGER PRIMARY KEY, name TEXT UNIQUE COLLATE NOCASE NOT NULL CHECK(length(trim(name))>0));
          CREATE TABLE IF NOT EXISTS members(list INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE, path TEXT NOT NULL REFERENCES songs(path), UNIQUE(list,path));")?;
        Ok(Self(db))
    }
    pub fn online_data<T: serde::de::DeserializeOwned + Default>(&self, key: &str) -> Result<T> {
        let text: String = self.0.query_row(
            "SELECT coalesce((SELECT value FROM config WHERE key=?),'null')",
            [key],
            |r| r.get(0),
        )?;
        Ok(serde_json::from_str(&text).unwrap_or_default())
    }
    pub fn save_online<T: serde::Serialize>(&self, key: &str, data: &T) -> Result<()> {
        let json = serde_json::to_string(data)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        self.0.execute(
            "INSERT OR REPLACE INTO config VALUES(?,?)",
            [key, json.as_str()],
        )?;
        Ok(())
    }
    pub fn effects(&self) -> Result<Effects> {
        use rusqlite::OptionalExtension;
        Ok(self
            .0
            .query_row(
                "SELECT enabled,normalize,gains FROM effects WHERE id=1",
                [],
                |r| {
                    let gains: crate::eq::Gains =
                        serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default();
                    Ok(Effects {
                        enabled: r.get(0)?,
                        normalize: r.get(1)?,
                        gains: gains.map(|v| v.clamp(-crate::eq::MAX_DB, crate::eq::MAX_DB)),
                    })
                },
            )
            .optional()?
            .unwrap_or_default())
    }
    pub fn save_effects(&self, e: Effects) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO effects VALUES(1,?,?,?)",
            (
                e.enabled,
                e.normalize,
                serde_json::json!(e.gains).to_string(),
            ),
        )?;
        Ok(())
    }
    pub fn lyric_state(&self, path: &str) -> Result<(Option<String>, i64)> {
        use rusqlite::OptionalExtension;
        Ok(self
            .0
            .query_row(
                if path.starts_with("https://") {
                    "SELECT lrc,delay_ms FROM online_lyrics WHERE path=?"
                } else {
                    "SELECT lrc,delay_ms FROM lyric_state WHERE path=?"
                },
                [path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .unwrap_or_default())
    }
    pub fn save_lyrics(&self, path: &str, lrc: Option<&str>, delay: i64) -> Result<()> {
        let table = if path.starts_with("https://") {
            "online_lyrics"
        } else {
            "lyric_state"
        };
        self.0.execute(&format!("INSERT INTO {table}(path,lrc,delay_ms) VALUES(?,?,?) ON CONFLICT(path) DO UPDATE SET lrc=coalesce(excluded.lrc,{table}.lrc),delay_ms=excluded.delay_ms"),(path,lrc,delay))?;
        Ok(())
    }
    pub fn record_play(&self, path: &str) -> Result<()> {
        self.0
            .execute("INSERT OR REPLACE INTO recent(path) VALUES(?)", [path])?;
        Ok(())
    }
    pub fn history(&self) -> Result<Vec<usize>> {
        self.0.prepare("WITH indexed AS (SELECT path,row_number() OVER (ORDER BY rowid)-1 AS idx FROM songs) SELECT idx FROM recent JOIN indexed USING(path) ORDER BY recent.rowid DESC LIMIT 200")?.query_map([],|r|r.get(0))?.collect()
    }
    pub fn save_session(&mut self, songs: &[(PathBuf, bool)], s: &Session) -> Result<()> {
        let tx = self.0.transaction()?;
        let path = |i: usize| songs.get(i).and_then(|row| row.0.to_str());
        tx.execute(
            "INSERT OR REPLACE INTO playback VALUES(1,?,?,?,?)",
            (
                s.current.and_then(path),
                s.position_ms,
                s.duration_ms,
                crate::audio::gain(s.volume),
            ),
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO preferences VALUES('volume_curve',1)",
            [],
        )?;
        tx.execute("DELETE FROM playback_queue", [])?;
        {
            let mut insert = tx.prepare("INSERT INTO playback_queue VALUES(?)")?;
            for &i in &s.queue {
                if let Some(p) = path(i) {
                    insert.execute([p])?;
                }
            }
        }
        tx.commit()
    }
    pub fn session(&self, songs: &[(PathBuf, bool)]) -> Result<Session> {
        use rusqlite::OptionalExtension;
        let by_path: std::collections::HashMap<_, _> = songs
            .iter()
            .enumerate()
            .map(|(i, row)| (row.0.as_path(), i))
            .collect();
        let lookup = |p: String| by_path.get(std::path::Path::new(&p)).copied();
        let (path, pos, duration, volume) = self
            .0
            .query_row(
                "SELECT current_path,position_ms,duration_ms,volume FROM playback WHERE id=1",
                [],
                |r| {
                    Ok((
                        r.get::<_, Option<String>>(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get::<_, f32>(3)?,
                    ))
                },
            )
            .optional()?
            .unwrap_or((None, 0, 0, crate::audio::gain(crate::audio::DEFAULT_VOLUME)));
        // Old sessions stored linear gain. Never make a quiet setting louder on upgrade.
        let migrated: bool = self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM preferences WHERE key='volume_curve' AND value=1)",
            [],
            |r| r.get(0),
        )?;
        let volume = volume.clamp(0., 1.).sqrt();
        let volume = if migrated {
            volume
        } else {
            volume.min(crate::audio::DEFAULT_VOLUME)
        };
        let mut queue = vec![];
        for path in self
            .0
            .prepare("SELECT path FROM playback_queue ORDER BY rowid")?
            .query_map([], |r| r.get(0))?
        {
            if let Some(i) = lookup(path?) {
                queue.push(i);
            }
        }
        let current = path.and_then(lookup);
        Ok(Session {
            current,
            queue,
            volume: volume.clamp(0., 1.),
            position_ms: if current.is_some() && (duration == 0 || pos < duration) {
                pos
            } else {
                0
            },
            duration_ms: duration,
        })
    }
    pub fn options(&self) -> Result<crate::preferences::Preferences> {
        let data: String = self.0.query_row(
            "SELECT coalesce((SELECT value FROM config WHERE key='pc'),'{}')",
            [],
            |r| r.get(0),
        )?;
        let mut p: crate::preferences::Preferences =
            serde_json::from_str(&data).unwrap_or_default();
        p.normalize();
        Ok(p)
    }
    pub fn save_options(&self, p: &crate::preferences::Preferences) -> Result<()> {
        let json = serde_json::to_string(p)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        self.0
            .execute("INSERT OR REPLACE INTO config VALUES('pc',?)", [json])?;
        Ok(())
    }
    pub fn appearance(&self) -> Result<crate::theme::Mode> {
        use crate::theme::Mode;
        let value:i64=self.0.query_row(
            "SELECT COALESCE((SELECT value FROM preferences WHERE key='appearance'), (SELECT value FROM preferences WHERE key='apple'), 0)",
            [], |r|r.get(0))?;
        Ok(match value {
            1 => Mode::Light,
            2 => Mode::Glass,
            _ => Mode::Dark,
        })
    }
    pub fn set_appearance(&self, mode: crate::theme::Mode) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO preferences VALUES('appearance',?)",
            [mode as i64],
        )?;
        Ok(())
    }
    pub fn import(&mut self, paths: &[PathBuf]) -> Result<()> {
        let tx = self.0.transaction()?;
        for path in paths {
            if let Some(p) = path.to_str() {
                tx.execute("INSERT OR IGNORE INTO songs(path) VALUES(?)", [p])?;
            }
        }
        tx.commit()
    }
    pub fn songs(&self) -> Result<Vec<(PathBuf, bool)>> {
        self.0
            .prepare("SELECT path,liked FROM songs ORDER BY rowid")?
            .query_map([], |r| {
                Ok((PathBuf::from(r.get::<_, String>(0)?), r.get(1)?))
            })?
            .collect()
    }
    // Use the public track URL for membership, never a temporary file or a signed audio URL.
    pub fn save_video(&mut self, video: &crate::youtube::Video) -> Result<()> {
        let url = video.url();
        let json = serde_json::to_string(video)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        let tx = self.0.transaction()?;
        tx.execute("INSERT OR IGNORE INTO songs(path) VALUES(?)", [&url])?;
        tx.execute("INSERT INTO online_songs(path,video) VALUES(?,?) ON CONFLICT(path) DO UPDATE SET video=excluded.video", [&url, &json])?;
        tx.commit()
    }
    pub fn videos(&self) -> Result<std::collections::HashMap<usize, crate::youtube::Video>> {
        let mut stmt = self.0.prepare("WITH indexed AS (SELECT path,row_number() OVER (ORDER BY rowid)-1 AS idx FROM songs) SELECT idx,path,video FROM online_songs JOIN indexed USING(path)")?;
        let mut rows = stmt.query([])?;
        let mut saved = std::collections::HashMap::new();
        while let Some(r) = rows.next()? {
            if let Ok(v) = serde_json::from_str::<crate::youtube::Video>(&r.get::<_, String>(2)?)
                && v.url() == r.get::<_, String>(1)?
            {
                saved.insert(r.get(0)?, v);
            }
        }
        Ok(saved)
    }
    pub fn playlists(&self) -> Result<Vec<(i64, String)>> {
        self.0
            .prepare("SELECT id,name FROM playlists ORDER BY id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    }
    pub fn create(&self, name: &str) -> Result<i64> {
        self.0
            .execute("INSERT INTO playlists(name) VALUES(?)", [name.trim()])?;
        Ok(self.0.last_insert_rowid())
    }
    pub fn create_with_song(&self, name: &str, path: &str) -> Result<i64> {
        let tx = self.0.unchecked_transaction()?;
        let id = self.create(name)?;
        self.membership(id, path, true)?;
        tx.commit()?;
        Ok(id)
    }
    pub fn rename_list(&self, id: i64, name: &str) -> Result<()> {
        self.0.execute(
            "UPDATE playlists SET name=? WHERE id=?",
            rusqlite::params![name.trim(), id],
        )?;
        Ok(())
    }
    pub fn delete_list(&self, id: i64) -> Result<()> {
        self.0.execute("DELETE FROM playlists WHERE id=?", [id])?;
        Ok(())
    }
    pub fn lists_for(&self, path: &str) -> Result<std::collections::HashSet<i64>> {
        self.0
            .prepare("SELECT list FROM members WHERE path=?")?
            .query_map([path], |r| r.get(0))?
            .collect()
    }
    pub fn membership(&self, id: i64, path: &str, add: bool) -> Result<()> {
        let sql = if add {
            "INSERT OR IGNORE INTO members(list,path) VALUES(?,?)"
        } else {
            "DELETE FROM members WHERE list=? AND path=?"
        };
        self.0.execute(sql, (id, path))?;
        Ok(())
    }
    pub fn member_count(&self, id: i64) -> Result<usize> {
        self.0
            .query_row("SELECT COUNT(*) FROM members WHERE list=?", [id], |r| {
                r.get(0)
            })
    }
    pub fn members(&self, id: i64) -> Result<Vec<usize>> {
        self.0.prepare("WITH indexed AS (SELECT path,row_number() OVER (ORDER BY rowid)-1 AS idx FROM songs) SELECT idx FROM members JOIN indexed USING(path) WHERE list=? ORDER BY members.rowid")?.query_map([id],|r|r.get(0))?.collect()
    }
    pub fn recommendation_members(&self) -> Result<Vec<(i64, usize)>> {
        self.0.prepare("WITH indexed AS (SELECT path,row_number() OVER (ORDER BY rowid)-1 AS idx FROM songs)
            SELECT list,idx FROM members JOIN indexed USING(path) ORDER BY list,members.rowid LIMIT 600")?
            .query_map([], |r| Ok((r.get(0)?,r.get(1)?)))?.collect()
    }
    pub fn utc_offset(&self) -> i64 {
        self.0
            .query_row(
                "SELECT unixepoch('now','localtime')-unixepoch('now')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0)
    }
    pub fn toggle(&self, path: &str) -> Result<()> {
        self.0
            .execute("UPDATE songs SET liked=NOT liked WHERE path=?", [path])?;
        Ok(())
    }
}
#[test]
fn effects_roundtrip() -> Result<()> {
    let db = Library::new(Connection::open_in_memory()?)?;
    assert_eq!(db.effects()?, Effects::default());
    let mut effects = Effects {
        enabled: true,
        normalize: true,
        gains: [-2.5; 10],
    };
    effects.gains[9] = 11.;
    db.save_effects(effects)?;
    assert_eq!(db.effects()?, effects);
    Ok(())
}
#[test]
fn playlist_survives_reopen_in_user_order() -> Result<()> {
    let file = std::env::temp_dir().join(format!(
        "meowsic-test-{}-{}.db",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut db = Library::new(Connection::open(&file)?)?;
    db.import(&["a".into(), "b".into(), "c".into()])?;
    db.save_lyrics("a", Some("[00:02]Hello"), 0)?;
    db.save_lyrics("a", None, -250)?;
    for path in ["b", "a", "b"] {
        db.record_play(path)?;
    }
    let id = db.create("  Ngày mới  ")?;
    assert!(db.create("Ngày mới").is_err());
    assert!(db.create("  ").is_err());
    for p in ["c", "a", "c"] {
        db.membership(id, p, true)?;
    }
    let s = Session {
        queue: vec![2, 0],
        current: Some(2),
        position_ms: 1450,
        duration_ms: 3000,
        volume: 0.23,
    };
    db.save_session(&db.songs()?, &s)?;
    drop(db);
    let db = Library::new(Connection::open(&file)?)?;
    assert_eq!(db.lyric_state("a")?, (Some("[00:02]Hello".into()), -250));
    assert_eq!(db.lyric_state("b")?, (None, 0));
    assert_eq!(db.history()?, [1, 0]);
    assert_eq!(db.session(&db.songs()?)?, s);
    let mut reordered = db.songs()?;
    reordered.reverse();
    assert_eq!(db.session(&reordered)?.queue, [0, 2]);
    assert_eq!(db.playlists()?, vec![(id, "Ngày mới".to_owned())]);
    assert_eq!(db.members(id)?, [2, 0]);
    db.membership(id, "c", false)?;
    assert_eq!(db.members(id)?, [0]);
    assert_eq!(db.songs()?.len(), 3);
    drop(db);
    std::fs::remove_file(file).unwrap();
    Ok(())
}
#[test]
fn importing_twice_keeps_favourite() -> Result<()> {
    let mut lib = Library::new(Connection::open_in_memory()?)?;
    use crate::theme::Mode;
    assert_eq!(lib.appearance()?, Mode::Dark);
    lib.0
        .execute("INSERT INTO preferences VALUES('apple',1)", [])?;
    assert_eq!(lib.appearance()?, Mode::Light);
    for mode in Mode::ALL {
        lib.set_appearance(mode)?;
        assert_eq!(lib.appearance()?, mode);
    }
    let p = PathBuf::from("Đêm.wav");
    lib.import(std::slice::from_ref(&p))?;
    lib.toggle("Đêm.wav")?;
    lib.import(std::slice::from_ref(&p))?;
    assert_eq!(lib.songs()?, vec![(p, true)]);
    Ok(())
}
#[test]
fn online_lyrics_and_settings() -> Result<()> {
    let db = Library::new(Connection::open_in_memory()?)?;
    let key = "https://example.org/video";
    db.save_lyrics(key, Some("[00:03]Một ngày"), 220)?;
    db.save_lyrics(key, None, -120)?;
    assert_eq!(db.lyric_state(key)?, (Some("[00:03]Một ngày".into()), -120));
    let mut p = db.options()?;
    p.name = "An".into();
    p.color = [46, 176, 244];
    p.dynamic = false;
    p.scale = 125;
    p.island = true;
    db.save_options(&p)?;
    assert!(db.options()? == p);
    Ok(())
}
#[test]
fn restore_quiet_volume_once() -> Result<()> {
    let mut db = Library::new(Connection::open_in_memory()?)?;
    assert_eq!(db.session(&[])?.volume, 0.25);
    db.0.execute("INSERT INTO playback VALUES(1,NULL,0,0,0.35)", [])?;
    assert_eq!(db.session(&[])?.volume, 0.25);
    db.0.execute("UPDATE playback SET volume=0.01", [])?;
    let mut s = db.session(&[])?;
    assert!((s.volume - 0.1).abs() < 1e-6);
    for value in [0., 0.75, 1.] {
        s.volume = value;
        db.save_session(&[], &s)?;
        assert_eq!(db.session(&[])?.volume, value);
    }
    Ok(())
}
