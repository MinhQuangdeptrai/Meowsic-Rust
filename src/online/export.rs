use super::*;
use crate::youtube::{Source, Stream, Video};

// Saving a track must not cancel a pending preview, prefetch or queue transition.
pub(crate) struct Export {
    pub url: String,
    pub title: String,
    result: mpsc::Receiver<Result<PathBuf, String>>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Export {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl Export {
    pub fn start(ctx: egui::Context, v: Video, folder: PathBuf) -> Self {
        let (tx, result) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let job = Self {
            url: v.url(),
            title: v.title.clone(),
            result,
            cancel: cancel.clone(),
        };
        std::thread::spawn(move || {
            let _ = tx.send(write_track(&v, &folder, &cancel));
            ctx.request_repaint();
        });
        job
    }
    pub fn poll(&self) -> Option<Result<PathBuf, String>> {
        match self.result.try_recv() {
            Ok(r) => Some(r),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err("Tải nhạc bị gián đoạn".into())),
        }
    }
}
fn filename(v: &Video, ext: &str) -> String {
    let clean = |s: &str| {
        s.chars()
            .filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c))
            .take(42)
            .collect::<String>()
    };
    let title = clean(&v.title);
    let artist = clean(&v.artist);
    format!(
        "{} - {}.{ext}",
        artist.trim(),
        title.trim().trim_end_matches('.')
    )
}
fn write_track(v: &Video, folder: &Path, cancel: &AtomicBool) -> Result<PathBuf, String> {
    let save = |ext: &str, reader: &mut dyn Read| {
        let path = folder.join(filename(v, ext));
        if path.exists() {
            return Err("Tên tệp đã tồn tại. Hãy chọn thư mục khác.".into());
        }
        save_audio(CancelReader(reader, cancel), &path)?;
        Ok(path)
    };
    match v.source {
        Source::YouTube => {
            let (mut reader, _) = crate::youtube::stream(Stream::Audio, &v.id, cancel, MAX_BYTES)?;
            save("m4a", &mut reader)
        }
        _ => {
            let track = crate::direct::Direct::open(v, cancel)?;
            let (ext, mut reader) = track.audio_file()?;
            save(ext, &mut reader)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn title_cannot_escape_destination() {
        let v:Video=serde_json::from_value(serde_json::json!({"id":"abc","artist":"../x","title":"A:B? / a*<>|","duration":"2:10","source":"YouTube"})).unwrap();
        let name = filename(&v, "m4a");
        assert_eq!(Path::new(&name).components().count(), 1);
        assert!(!name.contains(':'));
    }
    #[test]
    #[ignore = "public audio and temp files"]
    fn save_and_decode() {
        let dir = tempfile::tempdir().unwrap();
        let v:Video=serde_json::from_value(serde_json::json!({"id":"FN7ALfpGxiI","artist":"Sơn Tùng","title":"Nơi này có anh","duration":"4:38","source":"YouTube"})).unwrap();
        let p = write_track(&v, dir.path(), &AtomicBool::new(false)).unwrap();
        assert!(p.metadata().unwrap().len() > 100_000);
        let audio = rodio::Decoder::try_from(std::fs::File::open(p).unwrap()).unwrap();
        assert!(audio.take(500_000).any(|n| n.abs() > 0.0001));
    }
    #[test]
    #[ignore = "live SoundCloud audio"]
    fn save_soundcloud() {
        let dir = tempfile::tempdir().unwrap();
        let v:Video=serde_json::from_value(serde_json::json!({"id":"abcxyz16/gi-nh-anh-l-em-lofi-hot-tiktok","artist":"Lofi","title":"Lofi","duration":"3:36","source":"SoundCloud"})).unwrap();
        let p = write_track(&v, dir.path(), &AtomicBool::new(false)).unwrap();
        assert!(p.metadata().unwrap().len() > 100_000);
        let audio = rodio::Decoder::try_from(std::fs::File::open(p).unwrap()).unwrap();
        assert!(audio.take(500_000).any(|n| n.abs() > 0.0001));
    }
    #[test]
    #[ignore = "live TikTok audio"]
    fn save_tiktok() {
        let dir = tempfile::tempdir().unwrap();
        let v:Video=serde_json::from_value(serde_json::json!({"id":"@scout2015/video/6718335390845095173","artist":"Scout","title":"Clip","duration":"0:10","source":"TikTok"})).unwrap();
        let path = write_track(&v, dir.path(), &AtomicBool::new(false)).unwrap();
        let audio = rodio::Decoder::try_from(std::fs::File::open(path).unwrap()).unwrap();
        assert!(audio.take(500_000).any(|n| n.abs() > 0.0001));
    }
}
