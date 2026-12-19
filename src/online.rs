use eframe::egui;
mod export;
mod radio;
pub(crate) use export::Export;
mod taste;
use reqwest::Url;
use std::{
    io::{Read, Seek},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc,
    },
    time::Duration,
};
pub use taste::Action;
const MAX_BYTES: u64 = 100 * 1024 * 1024;
fn parse_url(input: &str) -> Result<Url, String> {
    let url = Url::parse(input.trim()).map_err(|_| "Địa chỉ không hợp lệ")?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return Err("Chỉ nhận HTTPS không kèm thông tin đăng nhập".into());
    }
    Ok(url)
}
// A dropped receiver prevents stale playback. Stop reading the old response too.
struct CancelReader<'a, R>(R, &'a AtomicBool);
impl<R: Read> Read for CancelReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.1.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("Đã hủy tải"));
        }
        self.0.read(buf)
    }
}

fn download(url: Url, path: &Path, cancel: &AtomicBool) -> Result<u64, String> {
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(90))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| "Không tạo được kết nối")?;
    let response = client
        .get(url)
        .send()
        .map_err(|_| "Không kết nối được máy chủ")?;
    if !response.status().is_success() {
        return Err(format!("Máy chủ trả về {}", response.status()));
    }
    if response.content_length().is_some_and(|n| n > MAX_BYTES) {
        return Err("Tệp vượt 100 MB".into());
    }
    save_audio(CancelReader(response, cancel), path)
}
struct Meter<'a, R> {
    inner: R,
    size: u64,
    bytes: u64,
    percent: &'a AtomicU8,
}
impl<R: Read> Read for Meter<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.bytes += n as u64;
        self.percent.store(
            (self.bytes * 100 / self.size).min(100) as u8,
            Ordering::Relaxed,
        );
        Ok(n)
    }
}
fn save_audio(reader: impl Read, path: &Path) -> Result<u64, String> {
    let mut tmp = tempfile::Builder::new()
        .prefix("meowsic-")
        .tempfile_in(path.parent().ok_or("Thiếu thư mục")?)
        .map_err(|e| e.to_string())?;
    let bytes = std::io::copy(&mut reader.take(MAX_BYTES + 1), &mut tmp).map_err(|e| {
        if e.get_ref()
            .is_some_and(|inner| inner.is::<reqwest::Error>())
        {
            "Mất kết nối khi tải nhạc. Hãy thử lại.".to_owned()
        } else {
            format!("Không tải được nhạc. {e}")
        }
    })?;
    if bytes > MAX_BYTES {
        return Err("Tệp vượt 100 MB".into());
    }
    tmp.rewind().map_err(|e| e.to_string())?;
    let mut decoder = rodio::Decoder::try_from(tmp.reopen().map_err(|e| e.to_string())?)
        .map_err(|_| "Đây không phải đường dẫn âm thanh trực tiếp được hỗ trợ")?;
    decoder.next().ok_or("Không đọc được âm thanh")?;
    drop(decoder);
    tmp.persist_noclobber(path)
        .map_err(|e| e.error.to_string())?;
    Ok(bytes)
}
#[derive(Clone)]
pub struct Preview {
    pub path: PathBuf,
    pub direct: Option<Arc<crate::direct::Direct>>,
    pub stream: Option<Arc<crate::youtube::progressive::Track>>,
    pub label: String,
    pub video: Option<crate::youtube::Video>,
    _dir: Arc<tempfile::TempDir>,
}
impl Preview {
    pub fn is_clip(&self) -> bool {
        self.direct.as_ref().is_some_and(|d| d.clip)
            || self.path.file_name().is_some_and(|f| f == "preview.mp3")
    }
}
#[cfg(test)]
impl Preview {
    pub fn fixture(video: crate::youtube::Video) -> Self {
        let dir = tempfile::tempdir().unwrap();
        Self {
            path: dir.path().to_owned(),
            label: video.title.clone(),
            video: Some(video),
            direct: None,
            stream: None,
            _dir: Arc::new(dir),
        }
    }
}
fn preview_url(data: &serde_json::Value) -> Result<Url, String> {
    let url = parse_url(
        data["preview_mp3_128_url"]
            .as_str()
            .ok_or("Bài này không có bản nghe thử MP3")?,
    )?;
    if url.origin() != Url::parse("https://api.soundcloud.com").unwrap().origin()
        || !url.path().starts_with("/tracks/")
    {
        return Err("Địa chỉ nghe thử không hợp lệ".into());
    }
    Ok(url)
}
fn soundcloud_preview(link: &str, label: String, cancel: &AtomicBool) -> Result<Preview, String> {
    let token = std::env::var("SOUNDCLOUD_ACCESS_TOKEN")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .ok_or("Chưa cấu hình quyền nghe thử SoundCloud")?;
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| "Không tạo được kết nối")?;
    let get = |url: Url| {
        if cancel.load(Ordering::Relaxed) {
            return Err("Đã hủy tải".to_owned());
        }
        let response = client
            .get(url)
            .header("Authorization", format!("OAuth {token}"))
            .send()
            .map_err(|_| "Không kết nối được SoundCloud".to_owned())?;
        if !response.status().is_success() {
            return Err(format!("SoundCloud: {}", response.status()));
        }
        Ok(response)
    };
    let json = |url| -> Result<serde_json::Value, String> {
        serde_json::from_reader(get(url)?.take(1024 * 1024))
            .map_err(|_| "Dữ liệu SoundCloud không hợp lệ".into())
    };
    let mut resolve = parse_url("https://api.soundcloud.com/resolve")?;
    resolve.query_pairs_mut().append_pair("url", link);
    let track = json(resolve)?;
    let urn = track["urn"]
        .as_str()
        .filter(|v| v.starts_with("soundcloud:tracks:") && v[18..].parse::<u64>().is_ok())
        .ok_or("Không xác định được mã bài SoundCloud")?;
    let streams = json(parse_url(&format!(
        "https://api.soundcloud.com/tracks/{urn}/streams"
    ))?)?;
    let response = get(preview_url(&streams)?)?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("preview.mp3");
    save_audio(CancelReader(response, cancel), &path)?;
    Ok(Preview {
        direct: None,
        stream: None,
        path,
        label,
        video: None,
        _dir: Arc::new(dir),
    })
}
fn preview(url: Url, cancel: &AtomicBool) -> Result<Preview, String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let label = url
        .path_segments()
        .and_then(|mut s| s.next_back())
        .filter(|s| !s.is_empty())
        .unwrap_or("HTTPS")
        .to_owned();
    let path = dir.path().join("preview.audio");
    download(url, &path, cancel)?;
    Ok(Preview {
        direct: None,
        stream: None,
        path,
        label,
        video: None,
        _dir: Arc::new(dir),
    })
}
fn start_stream(
    video: &crate::youtube::Video,
    kind: crate::youtube::Stream,
    cancel: &AtomicBool,
) -> Result<Option<Preview>, String> {
    let dir = Arc::new(tempfile::tempdir().map_err(|e| e.to_string())?);
    let Some(stream) =
        crate::youtube::progressive::Track::open(&video.id, kind, cancel, dir.clone())?
    else {
        return Ok(None);
    };
    Ok(Some(Preview {
        path: dir.path().to_owned(),
        direct: None,
        stream: Some(stream),
        video: Some(video.clone()),
        label: video.title.clone(),
        _dir: dir,
    }))
}
pub enum ResultFile {
    Saved(PathBuf),
    Temporary(Preview),
}
#[derive(Default)]
pub enum Order {
    #[default]
    Auto,
    Results,
    Station,
}
#[derive(Default)]
pub struct Download {
    pub radio: radio::Radio,
    pub action: Action,
    pub economical: bool,
    sequence: Vec<crate::youtube::Video>,
    pending_list: Option<(Order, Vec<crate::youtube::Video>)>,
    order: Order,
    priority: Vec<String>,
    pub saved_song: Option<crate::PendingSong>,
    warmed: Option<String>,
    prefetch: Option<(Arc<AtomicBool>, mpsc::Receiver<Option<Preview>>)>,
    progress: Option<Arc<AtomicU8>>,
    cache: std::collections::VecDeque<Preview>,
    input: String,
    pending: Option<mpsc::Receiver<Result<ResultFile, String>>>,
    cancel: Option<Arc<AtomicBool>>,
}
impl Drop for Download {
    fn drop(&mut self) {
        self.cancel_preview();
    }
}
impl Download {
    pub fn play_list(
        &mut self,
        ctx: egui::Context,
        video: crate::youtube::Video,
        list: &[crate::youtube::Video],
    ) {
        if self.saving() {
            return;
        }
        let order = crate::youtube::ordered(&video, list);
        self.play_result(ctx, video);
        self.pending_list = Some((Order::Auto, order));
    }
    pub fn start_order(
        &mut self,
        ctx: egui::Context,
        list: Vec<crate::youtube::Video>,
        order: Order,
    ) {
        if self.saving() || list.is_empty() {
            return;
        }
        self.play_result(ctx, list[0].clone());
        self.pending_list = Some((order, list));
    }
    pub fn fixed_order(&self) -> bool {
        matches!(self.order, Order::Results)
    }
    pub fn user_order(&self) -> bool {
        !matches!(self.order, Order::Auto) || !self.priority.is_empty()
    }
    pub fn station(&self) -> bool {
        matches!(self.order, Order::Station)
    }
    pub fn enqueue(
        &mut self,
        current: &Preview,
        video: crate::youtube::Video,
    ) -> Result<(), String> {
        let seed = current
            .video
            .as_ref()
            .ok_or("Không tìm thấy bài đang phát")?;
        if self.queue(Some(current)).is_none() {
            self.sequence = vec![seed.clone()];
            self.priority.clear();
        }
        let key = video.url();
        if seed.url() == key || self.priority.contains(&key) {
            return Err("Bài đang phát hoặc đã có trong hàng đợi".into());
        }
        self.stop_prefetch();
        self.sequence
            .retain(|v| v.source != video.source || v.id != video.id);
        let at = self.queue(Some(current)).unwrap().1;
        self.sequence.insert(
            (at + 1 + self.priority.len()).min(self.sequence.len()),
            video,
        );
        self.priority.push(key);
        Ok(())
    }
    pub fn queue(&self, current: Option<&Preview>) -> Option<(&[crate::youtube::Video], usize)> {
        let v = current?.video.as_ref()?;
        let at = self
            .sequence
            .iter()
            .position(|x| x.source == v.source && x.id == v.id)?;
        Some((&self.sequence, at))
    }
    pub fn shuffle_next(&mut self, current: Option<&Preview>) -> bool {
        use std::hash::{BuildHasher, RandomState};
        let Some((_, at)) = self.queue(current) else {
            return false;
        };
        self.stop_prefetch();
        self.priority.clear();
        self.radio.shuffled = true;
        let random = RandomState::new();
        self.sequence[at + 1..].sort_by_cached_key(|v| random.hash_one(&v.id));
        true
    }
    pub fn clear_next(&mut self, at: usize) {
        self.priority.clear();
        self.radio.clear();
        self.stop_prefetch();
        self.sequence.truncate(at + 1);
    }
    // Only skip a failed automatic transition. A manually selected track
    // must report its own error instead of silently switching songs.
    pub fn retry_radio(&mut self, ctx: &egui::Context, current: Option<&Preview>) -> bool {
        if self.action != Action::Auto || self.radio.failed >= 2 || self.radio.cleared {
            return false;
        }
        let Some((rows, at)) = self.queue(current) else {
            return false;
        };
        if at + 2 >= rows.len() {
            return false;
        }
        self.sequence.remove(at + 1);
        let next = self.sequence[at + 1].clone();
        self.radio.failed += 1;
        self.play_result(ctx.clone(), next);
        self.action = Action::Auto;
        true
    }
    pub fn neighbour(
        &self,
        current: &Preview,
        offset: isize,
        cycle: bool,
    ) -> Option<crate::youtube::Video> {
        let v = current.video.as_ref()?;
        if offset == 0 {
            return Some(v.clone());
        }
        let i = self
            .sequence
            .iter()
            .position(|t| t.source == v.source && t.id == v.id)?;
        let n = i as isize + offset;
        let next = if cycle {
            n.rem_euclid(self.sequence.len() as isize)
        } else {
            n
        };
        self.sequence.get(next as usize).cloned()
    }
    pub fn stop_prefetch(&mut self) {
        if let Some((cancel, _)) = self.prefetch.take() {
            cancel.store(true, Ordering::Release);
        }
        self.warmed = None;
    }
    fn remember(&mut self, track: Preview) {
        let Some(v) = &track.video else { return };
        if v.source != crate::youtube::Source::YouTube {
            return;
        }
        self.cache
            .retain(|p| p.video.as_ref().is_none_or(|old| old.id != v.id));
        self.cache.push_front(track);
        self.trim();
    }
    fn trim(&mut self) {
        // Account for chunks that may still arrive after a stream enters the cache.
        while self.cache.len() > 12 || self.cache_bytes(true) > 256 * 1024 * 1024 {
            self.cache.pop_back();
        }
    }
    pub fn prepare_next(&mut self, ctx: &egui::Context, next: Option<crate::youtube::Video>) {
        let Some(v) = next.filter(|v| v.source == crate::youtube::Source::YouTube) else {
            self.stop_prefetch();
            return;
        };
        if self.warmed.as_ref() == Some(&v.id) {
            return;
        }
        self.stop_prefetch();
        self.warmed = Some(v.id.clone());
        if self
            .cache
            .iter()
            .any(|p| p.video.as_ref().is_some_and(|track| track.id == v.id))
        {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        self.prefetch = Some((cancel.clone(), rx));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let ready = start_stream(&v, crate::youtube::Stream::Audio, &cancel)
                .ok()
                .flatten();
            if tx.send(ready).is_ok() {
                ctx.request_repaint();
            }
        });
    }
    fn start_preview(
        &mut self,
        ctx: egui::Context,
        fetch: impl FnOnce(&AtomicBool) -> Result<Preview, String> + Send + 'static,
    ) {
        if self.saving() {
            return;
        }
        self.cancel_preview();
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.cancel = Some(cancel.clone());
        std::thread::spawn(move || {
            if !cancel.load(Ordering::Relaxed)
                && tx.send(fetch(&cancel).map(ResultFile::Temporary)).is_ok()
            {
                ctx.request_repaint();
            }
        });
    }
    pub(crate) fn cached(&self, id: &str) -> Option<Preview> {
        self.cache
            .iter()
            .find(|p| {
                p.video
                    .as_ref()
                    .is_some_and(|v| v.source == crate::youtube::Source::YouTube && v.id == id)
            })
            .cloned()
    }
    pub fn play_result(&mut self, ctx: egui::Context, video: crate::youtube::Video) {
        self.action = Action::Pick;
        use crate::youtube::{Source, Stream};
        if self.saving() {
            return;
        }
        if video.source == Source::YouTube
            && let Some(cached) = self.cached(&video.id)
        {
            self.start_preview(ctx, move |_| Ok(cached));
            return;
        }
        let kind = if self.economical {
            Stream::SmallAudio
        } else {
            Stream::Audio
        };
        let progress = Arc::new(AtomicU8::new(0));
        let indicator = progress.clone();
        self.start_preview(ctx, move |cancel| {
            let label = video.title.clone();
            let mut track = match video.source {
                Source::YouTube => {
                    if let Some(track) = start_stream(&video, kind, cancel)? {
                        return Ok(track);
                    }
                    // Compatibility path for media without an sidx fragment index.
                    let (response, size) =
                        crate::youtube::stream(kind, &video.id, cancel, MAX_BYTES)?;
                    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
                    let path = dir.path().join("track.m4a");
                    let bytes = save_audio(
                        Meter {
                            inner: response,
                            bytes: 0,
                            size,
                            percent: &indicator,
                        },
                        &path,
                    )?;
                    if bytes != size {
                        return Err("Tải nhạc bị gián đoạn, hãy thử lại".into());
                    }
                    Preview {
                        direct: None,
                        stream: None,
                        path,
                        label,
                        video: None,
                        _dir: Arc::new(dir),
                    }
                }
                Source::SoundCloud | Source::TikTok => {
                    match crate::direct::Direct::open(&video, cancel) {
                        Ok(direct) => {
                            let dir = Arc::new(tempfile::tempdir().map_err(|e| e.to_string())?);
                            let label = if direct.clip {
                                format!("{} · Nghe thử", label)
                            } else {
                                label
                            };
                            Preview {
                                direct: Some(direct),
                                stream: None,
                                label,
                                path: dir.path().to_owned(),
                                video: None,
                                _dir: dir,
                            }
                        }
                        Err(_)
                            if video.source == Source::SoundCloud
                                && std::env::var_os("SOUNDCLOUD_ACCESS_TOKEN").is_some() =>
                        {
                            soundcloud_preview(&video.url(), format!("{label} · Nghe thử"), cancel)?
                        }
                        Err(e) => return Err(e),
                    }
                }
            };
            track.video = Some(video);
            Ok(track)
        });
        self.progress = Some(progress);
    }
    pub fn bytes(&self) -> u64 {
        self.cache_bytes(false)
    }
    fn cache_bytes(&self, reserve: bool) -> u64 {
        self.cache
            .iter()
            .map(|p| {
                p.stream.as_ref().map_or_else(
                    || p.path.metadata().map_or(0, |m| m.len()),
                    |s| if reserve { s.cache_limit() } else { s.bytes() },
                )
            })
            .sum()
    }
    pub fn clear_cache(&mut self) {
        self.stop_prefetch();
        self.cache.clear()
    }
    pub fn cancel_preview(&mut self) {
        self.saved_song = None;
        self.action = Action::Pick;
        self.stop_prefetch();
        self.pending_list = None;
        self.progress = None;
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
            self.pending = None;
        }
    }
    pub fn leave_radio(&mut self) {
        self.order = Order::Auto;
        self.priority.clear();
        self.sequence.clear();
        self.radio = Default::default();
        self.stop_prefetch();
    }
    pub fn saving(&self) -> bool {
        self.pending.is_some() && self.cancel.is_none()
    }
    pub fn preview_pending(&self) -> bool {
        self.cancel.is_some()
    }
    pub fn cancel_button(&mut self, ui: &mut egui::Ui) {
        if self.preview_pending()
            && let Some(progress) = &self.progress
        {
            let percent = progress.load(Ordering::Relaxed);
            if percent > 0 {
                ui.add(
                    egui::ProgressBar::new(percent as f32 / 100.)
                        .desired_width(105.)
                        .show_percentage(),
                );
            }
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
        if self.preview_pending() && ui.button("Hủy tải").clicked() {
            self.cancel_preview();
        }
    }
    pub fn ui(&mut self, ui: &mut egui::Ui) -> Result<(), String> {
        if self.saving() {
            ui.label("Đang tải nhạc…");
            return Ok(());
        }
        self.cancel_button(ui);
        ui.label("Link âm thanh HTTPS trực tiếp · tối đa 100 MB");
        ui.add(
            egui::TextEdit::singleline(&mut self.input)
                .hint_text("https://…/song.mp3")
                .desired_width(310.),
        );
        if ui.button("Nghe sau khi tải tạm").clicked() {
            let url = parse_url(&self.input)?;
            self.start_preview(ui.ctx().clone(), move |cancel| preview(url, cancel));
            self.input.clear();
            ui.close();
        } else if ui.button("Lưu và thêm vào thư viện").clicked() {
            let url = parse_url(&self.input)?;
            let ext = Path::new(url.path())
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_lowercase();
            if !crate::FORMATS.contains(&ext.as_str()) {
                return Err("Link cần đuôi MP3, WAV, FLAC, M4A hoặc OGG".into());
            }
            if let Some(path) = rfd::FileDialog::new()
                .set_file_name(format!("Meowsic.{ext}"))
                .add_filter("Nhạc", &[ext.as_str()])
                .save_file()
            {
                if path.exists() {
                    return Err("Tên đã tồn tại, hãy chọn tên khác".into());
                }
                if !path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case(&ext))
                {
                    return Err("Đuôi tệp phải giống đường dẫn".into());
                }
                self.cancel_preview();
                let (tx, rx) = mpsc::channel();
                self.pending = Some(rx);
                self.input.clear();
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let _ = tx.send(
                        download(url, &path, &AtomicBool::new(false))
                            .map(|_| ResultFile::Saved(path)),
                    );
                    ctx.request_repaint();
                });
                ui.close();
            }
        }
        Ok(())
    }
    pub fn poll(&mut self) -> Option<Result<ResultFile, String>> {
        if let Some((_, rx)) = &self.prefetch
            && let Ok(track) = rx.try_recv()
        {
            self.prefetch = None;
            if let Some(track) = track {
                self.remember(track);
            }
        }
        let mut result = match self.pending.as_ref()?.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Err("Quá trình tải bị gián đoạn".into()),
        };
        self.pending = None;
        self.cancel = None;
        self.progress = None;
        if let Ok(ResultFile::Temporary(track)) = &mut result {
            if let Some(video) = &mut track.video {
                if video.duration.is_empty()
                    && let Some(direct) = &track.direct
                {
                    use crate::youtube::progressive::StreamTrack;
                    let secs = direct.format().2.as_secs();
                    video.duration = format!("{}:{:02}", secs / 60, secs % 60);
                }
            }
            if let Some((mode, mut list)) = self.pending_list.take() {
                self.order = mode;
                self.priority.clear();
                self.radio.restart();
                if let Some(video) = &track.video
                    && video.short_song()
                    && !list.iter().any(|v| v.url() == video.url())
                {
                    list.insert(0, video.clone());
                }
                self.sequence = list;
            } else if let Some(video) = &track.video
                && video.is_vpop()
                && !self.fixed_order()
                && self
                    .sequence
                    .iter()
                    .any(|v| v.id == video.id && v.source == video.source)
            {
                // A Vietnamese track can also be picked from a previously mixed queue.
                self.sequence
                    .retain(|v| v.is_vpop() || self.priority.contains(&v.url()));
            }
            if let Some((_, at)) = self.queue(Some(track)) {
                let tail = &self.sequence[at + 1..];
                self.priority.retain(|k| tail.iter().any(|v| v.url() == *k));
            }
            self.remember(track.clone());
        }
        self.pending_list = None;
        Some(result)
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
}
#[test]
fn soundcloud_preview_limits() {
    use serde_json::json;
    assert!(
        preview_url(
            &json!({"preview_mp3_128_url":"https://api.soundcloud.com/tracks/1/streams/uuid/"})
        )
        .is_ok()
    );
    for bad in [
        "https://other.invalid/tracks/1",
        "https://api.soundcloud.com:1234/tracks/1",
        "http://api.soundcloud.com/tracks/1",
    ] {
        assert!(preview_url(&json!({"preview_mp3_128_url":bad})).is_err());
    }
    assert!(
        preview_url(&json!({"hls_mp3_128_url":"https://api.soundcloud.com/tracks/1"})).is_err()
    );
}
#[test]
fn reject_invalid_media() {
    assert!(parse_url("http://example.org/a.wav").is_err());
    assert!(parse_url("https://user@example.org/a.wav").is_err());
    let temp = tempfile::tempdir().unwrap();
    let p = temp.path().join("song.mp3");
    assert!(save_audio(&b"<html>not music</html>"[..], &p).is_err());
    assert!(!p.exists());
}
#[test]
fn replacing_preview_cancels_reads_and_discards_late_results() {
    let ctx = egui::Context::default();
    let mut jobs = Download::default();
    let (ready, started) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let (done, result) = mpsc::channel();
    jobs.start_preview(ctx.clone(), move |cancel| {
        let mut reader = CancelReader(&b"abc"[..], cancel);
        let mut buf = [0];
        reader.read_exact(&mut buf).unwrap();
        ready.send(()).unwrap();
        wait.recv().unwrap();
        done.send(reader.read(&mut buf).is_err()).unwrap();
        Err("old request".into())
    });
    started.recv_timeout(Duration::from_secs(3)).unwrap();
    jobs.start_preview(ctx, |_| Err("new request".into()));
    release.send(()).unwrap();
    assert!(result.recv_timeout(Duration::from_secs(3)).unwrap());
    let start = std::time::Instant::now();
    while jobs.busy() {
        if let Some(r) = jobs.poll() {
            assert_eq!(r.err().as_deref(), Some("new request"));
        }
        assert!(start.elapsed() < Duration::from_secs(3));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!jobs.preview_pending());
    assert!(jobs.poll().is_none());
}

#[test]
fn saved_download_survives_preview_actions() {
    let mut jobs = Download::default();
    let (tx, rx) = mpsc::channel();
    jobs.pending = Some(rx);
    jobs.cancel_preview();
    jobs.start_preview(egui::Context::default(), |_| Err("preview".into()));
    assert!(jobs.saving());
    tx.send(Ok(ResultFile::Saved("saved.wav".into()))).unwrap();
    assert!(matches!(jobs.poll(), Some(Ok(ResultFile::Saved(_)))));
}

#[test]
#[ignore = "public MP3, MEOWSIC_TEST_WAV and real output device"]
fn preview_playback() {
    use eframe::App;
    let ctx = egui::Context::default();
    let mut db = crate::Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    db.import(&[std::env::var_os("MEOWSIC_TEST_WAV").unwrap().into()])
        .unwrap();
    let mut app = crate::Meowsic::from_library(&ctx, db).unwrap();
    app.volume = 0.005;
    let url = parse_url("https://www.soundhelix.com/examples/mp3/SoundHelix-Song-1.mp3").unwrap();
    app.download
        .start_preview(ctx.clone(), move |cancel| preview(url, cancel));
    let mut frame = eframe::Frame::_new_kittest();
    let start = std::time::Instant::now();
    while app.download.busy() {
        assert!(start.elapsed() < Duration::from_secs(95));
        std::thread::sleep(Duration::from_millis(100));
        let _ = ctx.run(Default::default(), |ctx| app.update(ctx, &mut frame));
    }
    assert!(app.error.is_empty(), "{}", app.error);
    let path = app.preview.as_ref().unwrap().path.clone();
    let player = app.audio.player.as_ref().unwrap();
    std::thread::sleep(Duration::from_millis(450));
    let pos = player.get_pos();
    assert!(pos > Duration::from_millis(100));
    player.try_seek(Duration::from_secs(15)).unwrap();
    std::thread::sleep(Duration::from_millis(250));
    println!("HTTPS player: {pos:?}, after seek: {:?}", player.get_pos());
    assert!((15000..16000).contains(&player.get_pos().as_millis()));
    app.download.start_preview(ctx, |_| Err("stale".into()));
    assert!(app.play(0), "{}", app.error);
    assert!(!app.download.busy());
    assert_eq!(app.current, Some(0));
    assert!(app.preview.is_none());
    std::thread::sleep(Duration::from_millis(200));
    assert!(app.audio.player.as_ref().unwrap().get_pos() < Duration::from_secs(1));
    assert!(!path.exists());
}
#[test]
#[ignore = "public audio network probe"]
fn direct_audio_probe() {
    let temp = tempfile::tempdir().unwrap();
    let p = temp.path().join("test.mp3");
    let bytes = download(
        parse_url("https://www.soundhelix.com/examples/mp3/SoundHelix-Song-1.mp3").unwrap(),
        &p,
        &AtomicBool::new(false),
    )
    .unwrap();
    let count = rodio::Decoder::try_from(std::fs::File::open(&p).unwrap())
        .unwrap()
        .take(44100)
        .count();
    println!("HTTPS {bytes} bytes, {count} decoded samples");
    assert_eq!(count, 44100);
    let original = std::fs::read(&p).unwrap();
    assert!(save_audio(original.as_slice(), &p).is_err());
    assert_eq!(original, std::fs::read(p).unwrap());
}
