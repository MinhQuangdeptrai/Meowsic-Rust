use eframe::egui;
use lofty::{
    config::ParseOptions,
    prelude::{Accessor, TaggedFileExt},
    probe::Probe,
};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

#[derive(Default)]
pub struct Info {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
}
impl Info {
    fn read(path: &Path) -> Option<Self> {
        let file = Probe::open(path)
            .ok()?
            .options(
                ParseOptions::new()
                    .read_properties(false)
                    .read_cover_art(false),
            )
            .read()
            .ok()?;
        let tag = file.primary_tag().or_else(|| file.first_tag())?;
        Some(Self {
            title: tag.title().unwrap_or_default().trim().into(),
            artist: tag.artist().unwrap_or_default().trim().into(),
            genre: tag.genre().unwrap_or_default().trim().into(),
            album: tag.album().unwrap_or_default().trim().into(),
        })
    }
    #[cfg(test)]
    pub fn label(&self, path: &Path) -> String {
        let title = if self.title.is_empty() {
            crate::title(path)
        } else {
            self.title.clone()
        };
        if self.artist.is_empty() {
            title
        } else {
            format!("{title}   ·   {}", self.artist)
        }
    }
    pub fn matches(&self, path: &Path, q: &str) -> bool {
        [&self.title, &self.artist, &self.album]
            .iter()
            .any(|s| s.to_lowercase().contains(q))
            || crate::title(path).to_lowercase().contains(q)
    }
}

pub struct Index {
    pub rows: Vec<Info>,
    jobs: mpsc::Sender<Vec<(usize, PathBuf)>>,
    results: mpsc::Receiver<(usize, Info)>,
}
impl Index {
    pub fn new(ctx: egui::Context, songs: &[(PathBuf, bool)]) -> Self {
        let (jobs, rx) = mpsc::channel::<Vec<(usize, PathBuf)>>();
        let (tx, results) = mpsc::channel();
        std::thread::spawn(move || {
            for batch in rx {
                for (id, path) in batch {
                    if let Some(info) = Info::read(&path) {
                        if tx.send((id, info)).is_err() {
                            return;
                        }
                    }
                    if id % 64 == 63 {
                        ctx.request_repaint();
                    }
                }
                ctx.request_repaint();
            }
        });
        let mut index = Self {
            rows: vec![],
            jobs,
            results,
        };
        index.extend(songs);
        index
    }
    pub fn extend(&mut self, songs: &[(PathBuf, bool)]) {
        // Library imports append in rowid order, so existing slots are stable.
        let start = self.rows.len();
        self.rows.resize_with(songs.len(), Default::default);
        let _ = self.jobs.send(
            songs
                .iter()
                .enumerate()
                .skip(start)
                .filter(|(_, (p, _))| !p.as_os_str().as_encoded_bytes().starts_with(b"https://"))
                .map(|(i, (p, _))| (i, p.clone()))
                .collect(),
        );
    }
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        for (i, info) in self.results.try_iter() {
            if let Some(row) = self.rows.get_mut(i) {
                *row = info;
                changed = true;
            }
        }
        changed
    }
}
#[test]
fn read_tag_from_wav_on_disk() {
    use lofty::{
        config::WriteOptions,
        prelude::TagExt,
        tag::{Tag, TagType},
    };
    let path = std::env::temp_dir().join(format!(
        "meowsic-index-{}-{}.wav",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut f = std::fs::File::create_new(&path).unwrap();
    use std::io::Write;
    f.write_all(b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x02\0\0\0\0\0").unwrap();
    drop(f);
    let mut tag = Tag::new(TagType::RiffInfo);
    tag.set_title("Sunrise".into());
    tag.set_artist("Echo".into());
    tag.set_album("Night".into());
    tag.save_to_path(&path, WriteOptions::default()).unwrap();
    let info = Info::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(info.label(&path), "Sunrise   ·   Echo");
    assert_eq!(info.album, "Night");
}
#[test]
fn search_by_tag_and_filename() {
    let p = Path::new("01.wav");
    let info = Info {
        title: "Nắng".into(),
        artist: "Vũ".into(),
        album: "Bầu trời".into(),
        genre: String::new(),
    };
    assert_eq!(info.label(p), "Nắng   ·   Vũ");
    for q in ["vũ", "nắng", "trời", "01"] {
        assert!(info.matches(p, q));
    }
}
