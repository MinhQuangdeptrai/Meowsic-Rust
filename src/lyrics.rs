use eframe::egui::{self, RichText};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::{io::Read, path::Path, time::Duration};

struct Pending {
    rx: mpsc::Receiver<Result<String, String>>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

// Preserve millisecond precision and feed shared lines through the existing LRC cache and renderer.
fn rustamic_lrc(lines: Vec<dynamic_rust::LyricLine>) -> Option<String> {
    use std::fmt::Write;
    let mut out = String::new();
    let mut has_text = false;
    for line in lines.into_iter().take(10000) {
        if !(0.0..86400.0).contains(&line.time_secs) {
            continue;
        }
        let ms = (line.time_secs * 1000.).round() as u64;
        let text = line.text.replace(['\n', '\r'], " ");
        has_text |= !text.trim().is_empty();
        writeln!(
            out,
            "[{:02}:{:02}.{:03}]{}",
            ms / 60000,
            (ms / 1000) % 60,
            ms % 1000,
            text
        )
        .ok()?;
        if out.len() > 512 * 1024 {
            return None;
        }
    }
    has_text.then_some(out)
}

const NO_MATCH: &str = "Chưa tìm thấy lời phù hợp. Bạn có thể sửa tên bài và nghệ sĩ.";
const PLAIN: &str = "[meowsic:plain]\n";
pub struct Track<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub path: &'a str,
    pub online: bool,
    pub video_id: Option<&'a str>,
}
#[derive(Default)]
pub struct Lyrics {
    lines: Vec<(u64, String)>,
    plain: Option<String>,
    highlighted: Option<usize>,
    pub open: bool,
    manual: bool,
    pending: Option<Pending>,
    checked_key: Option<String>,
    user_lookup: bool,
    status: String,
    delay: i64,
    pub duration: Option<Duration>,
    correction: Option<(String, String)>,
}
pub(crate) fn key(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.to_lowercase()
        .nfkd()
        .filter(|c| c.is_alphanumeric())
        .map(|c| if c == 'đ' { 'd' } else { c })
        .collect()
}
fn without_feature(s: &str) -> &str {
    let lower = s.to_ascii_lowercase();
    [
        " feat. ",
        " ft. ",
        " feat ",
        " ft ",
        " featuring ",
        " (feat.",
        " (ft.",
        " (cùng với ",
    ]
    .iter()
    .filter_map(|marker| lower.find(marker))
    .min()
    .map_or(s, |i| s[..i].trim_end())
}
fn primary(s: &str) -> &str {
    let s = without_feature(s);
    s.split([',', '&', '/'])
        .next()
        .unwrap_or(s)
        .split(" x ")
        .next()
        .unwrap_or(s)
        .trim()
}
fn select_lyrics(
    body: &[u8],
    title: &str,
    artist: &str,
    duration: Option<Duration>,
) -> Result<String, String> {
    let data: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| "Phản hồi không hợp lệ")?;
    let rows = data.as_array().ok_or("Không đọc được kết quả")?;
    let name = key(without_feature(title));
    let band = key(primary(artist));
    rows.iter()
        .filter_map(|row| {
            let song = row["trackName"].as_str()?;
            let singer = row["artistName"].as_str()?;
            if name.is_empty()
                || band.is_empty()
                || key(without_feature(song)) != name
                || key(primary(singer)) != band
            {
                return None;
            }
            let sync = row["syncedLyrics"]
                .as_str()
                .filter(|s| s.len() <= 512 * 1024 && !Lyrics::parse(s).lines.is_empty());
            let text = sync.or_else(|| {
                row["plainLyrics"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty() && s.len() <= 512 * 1024)
            })?;
            let diff = match (duration, row["duration"].as_f64()) {
                (Some(d), Some(t)) if t > 0. => {
                    let delta = (d.as_secs_f64() - t).abs();
                    if delta > 30.0_f64.min(8. + t * 0.06) {
                        return None;
                    }
                    (delta * 1000.) as u64
                }
                _ => u64::MAX,
            };
            Some((
                (
                    sync.is_none(),
                    diff,
                    key(singer) != key(artist),
                    song.to_lowercase() != title.to_lowercase(),
                ),
                text,
            ))
        })
        .min_by_key(|p| p.0)
        .map(|(score, text)| {
            if score.0 {
                format!("{PLAIN}{text}")
            } else {
                text.to_owned()
            }
        })
        .ok_or_else(|| NO_MATCH.into())
}
// Remove common channel and video labels before the first lookup.
pub(crate) fn song_query<'a>(title: &'a str, artist: &'a str) -> (&'a str, &'a str) {
    let artist = artist
        .trim()
        .trim_end_matches(" - Topic")
        .trim_end_matches(" Official")
        .trim_end_matches(" OFFICIAL")
        .trim_end_matches("VEVO")
        .trim();
    let mut fields = title.split('|').map(str::trim);
    let mut track = fields.next().unwrap_or(title);
    // Some channels put their own name before the title in a pipe-separated label.
    if let Some(next) = fields.next()
        && !artist.is_empty()
        && key(track) == key(artist)
        && ![
            "",
            "official",
            "mv",
            "officialmv",
            "officialvideo",
            "audio",
            "officialaudio",
            "lyrics",
            "officialmusicvideo",
        ]
        .contains(&key(next).as_str())
    {
        track = next;
    }
    for tag in ["[Lyrics]", "[Vietsub]", "[MV]", "[Official MV]", "[LYRICS]"] {
        track = track.strip_prefix(tag).unwrap_or(track).trim();
    }
    for marker in [" (", " ["] {
        if let Some((name, tag)) = track.split_once(marker)
            && ["official", "video", "lyrics", "audio", "visualizer", "mv"]
                .iter()
                .any(|key| tag.to_lowercase().contains(key))
        {
            track = name.trim();
        }
    }
    if let Some((a, b)) = split_pair(track) {
        if key(primary(a)) == key(artist) {
            return (b, primary(a));
        }
        if key(primary(b)) == key(artist) {
            return (a, primary(b));
        }
    }
    (track, artist)
}
fn split_pair(s: &str) -> Option<(&str, &str)> {
    [" - ", " – ", " — "]
        .iter()
        .find_map(|sep| s.split_once(sep))
        .map(|(a, b)| (a.trim(), b.trim()))
}
fn candidates<'a>(title: &'a str, artist: &'a str) -> Vec<(&'a str, &'a str)> {
    // SMTC may provide a channel such as "HNGLE / hưng lê". Match the primary
    // name against both sides of a dash before assuming a title-first upload.
    let (track, band) = song_query(title, primary(artist));
    let mut out = vec![(track, band)];
    if let Some((a, b)) = split_pair(track) {
        out = vec![(a, primary(b)), (b, primary(a)), (track, band)];
    } else if let Some((_, rest)) = title.split_once('|') {
        let other = rest.split('|').next().unwrap_or("").trim();
        if ![
            "mv",
            "officialmv",
            "lyrics",
            "officialvideo",
            "officialmusicvideo",
            "officialaudio",
            "audio",
            "",
        ]
        .contains(&key(other).as_str())
        {
            out.push((track, primary(other)));
            out.push((other, primary(track)));
        }
    }
    for (a, b) in &mut out {
        *a = without_feature(a);
        *b = primary(b);
    }
    out.retain(|(a, b)| !a.is_empty() && !b.is_empty());
    out
}
#[test]
fn clean_video_title() {
    assert_eq!(
        song_query(
            "SƠN TÙNG M-TP | HÃY TRAO CHO ANH | Official MV",
            "Sơn Tùng M-TP Official"
        ),
        ("HÃY TRAO CHO ANH", "Sơn Tùng M-TP")
    );
    assert_eq!(
        song_query("Artist | Official MV", "Artist"),
        ("Artist", "Artist")
    );
    assert_eq!(
        song_query("Coldplay - Yellow (Official Video)", "Coldplay - Topic"),
        ("Yellow", "Coldplay")
    );
    assert_eq!(
        song_query("Tình ca - Hạ | MV", "Hạ Official"),
        ("Tình ca", "Hạ")
    );
    assert_eq!(
        song_query("Song (Live)", "Artist"),
        ("Song (Live)", "Artist")
    );
}
fn lookup(
    title: &str,
    artist: &str,
    duration: Option<Duration>,
    broad: bool,
) -> Result<String, String> {
    let mut body = Vec::new();
    let request = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("Meowsic-Rust/0.1.0")
        .build()
        .map_err(|_| "Không khởi tạo được kết nối")?
        .get("https://lrclib.net/api/search");
    let res = if broad {
        request.query(&[("track_name", title)])
    } else {
        request.query(&[("track_name", title), ("artist_name", artist)])
    }
    .send()
    .map_err(|_| "Không kết nối được LRCLIB")?
    .error_for_status()
    .map_err(|e| format!("LRCLIB: {:?}", e.status()))?;
    res.take(2_097_153)
        .read_to_end(&mut body)
        .map_err(|_| "Lỗi tải lời")?;
    if body.len() > 2_097_152 {
        return Err("Kết quả quá lớn".into());
    }
    select_lyrics(&body, title, artist, duration)
}
fn timestamp(s: &str) -> Option<u64> {
    let (minutes, rest) = s.split_once(':')?;
    let (seconds, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    let secs = seconds.parse::<u64>().ok()?;
    if secs >= 60 || fraction.len() > 3 || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let ms = fraction.parse::<u64>().unwrap_or(0) * 10u64.pow(3 - fraction.len() as u32);
    Some(u64::from(minutes.parse::<u32>().ok()?) * 60000 + secs * 1000 + ms)
}
impl Lyrics {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.plain.is_none()
    }
    pub fn online(
        &mut self,
        ui: &mut egui::Ui,
        title: &str,
        artist: &str,
        db: &crate::library::Library,
        path: &str,
        show_offset: bool,
    ) {
        if self.plain.is_some() && self.pending.is_none() {
            ui.weak("Lời chưa có mốc thời gian");
            return;
        }
        if !self.lines.is_empty() && self.pending.is_none() {
            if !show_offset {
                return;
            }
            let old = self.delay;
            ui.horizontal(|ui| {
                if ui
                    .small_button("−")
                    .on_hover_text("Sớm hơn 100 ms")
                    .clicked()
                {
                    self.delay = (self.delay - 100).max(-30000);
                }
                if ui
                    .small_button(format!("{:+} ms", self.delay))
                    .on_hover_text("Đặt lại")
                    .clicked()
                {
                    self.delay = 0;
                }
                if ui
                    .small_button("+")
                    .on_hover_text("Muộn hơn 100 ms")
                    .clicked()
                {
                    self.delay = (self.delay + 100).min(30000);
                }
            });
            if old != self.delay {
                if let Err(e) = db.save_lyrics(path, None, self.delay) {
                    self.status = e.to_string();
                }
            }
            if !self.status.is_empty() {
                ui.weak(&self.status);
            }
            return;
        }
        if let Some(rx) = &self.pending {
            match rx.rx.try_recv() {
                Ok(Ok(text)) => {
                    self.apply(&text, db, path);
                    return;
                }
                Ok(Err(e)) => {
                    self.status = e;
                    self.pending = None;
                    self.user_lookup = false;
                    if self.status.is_empty() && self.plain.is_some() {
                        return;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.label("Đang tìm lời…");
                    return;
                }
                Err(_) => {
                    self.status = "Đã ngắt tìm lời".into();
                    self.pending = None;
                    self.user_lookup = false;
                }
            }
        }
        if !self.status.is_empty() {
            ui.weak(&self.status);
        }
        let (song, band) = self.correction.get_or_insert_with(|| {
            let (a, b) = candidates(title, artist)
                .into_iter()
                .next()
                .unwrap_or((title, artist));
            (a.to_owned(), b.to_owned())
        });
        ui.add(egui::TextEdit::singleline(song).hint_text("Tên bài hát"));
        ui.add(egui::TextEdit::singleline(band).hint_text("Nghệ sĩ"));
        if ui
            .add_enabled(
                !song.trim().is_empty() && !band.trim().is_empty(),
                egui::Button::new("Tìm lời trên LRCLIB"),
            )
            .clicked()
        {
            let (a, b) = (song.clone(), band.clone());
            self.start_lookup(ui.ctx(), &a, &b, None, true);
        }
    }
    fn apply(&mut self, text: &str, db: &crate::Library, path: &str) {
        let mut parsed = Self::parse(text);
        parsed.duration = self.duration;
        parsed.open = self.open;
        parsed.delay = self.delay;
        parsed.checked_key = self.checked_key.take();
        parsed.user_lookup = self.user_lookup;
        *self = parsed;
        if let Err(e) = db.save_lyrics(path, Some(text), self.delay) {
            self.status = e.to_string();
        }
    }
    pub fn follow(
        &mut self,
        ctx: &egui::Context,
        source: Track<'_>,
        island: &crate::island::Island,
        db: &crate::Library,
    ) {
        // Local LRC files and previously synced lyrics take priority over background work.
        if !self.lines.is_empty() || self.user_lookup || source.title.trim().is_empty() {
            return;
        }
        let secs = self.duration.unwrap_or_default().as_secs_f64();
        let key = dynamic_rust::media_lyrics_key(source.title, source.artist, secs);
        if let Some(text) = island.take_lyrics(&key).and_then(rustamic_lrc) {
            self.apply(&text, db, source.path);
            return;
        }
        if self.checked_key.as_deref() == Some(key.as_str()) {
            return;
        }
        self.checked_key = Some(key);
        self.start_lookup(ctx, source.title, source.artist, Some(source), false);
    }
    pub fn reload(&mut self, ctx: &egui::Context, title: &str, artist: &str) {
        self.start_lookup(ctx, title, artist, None, false);
    }
    fn start_lookup(
        &mut self,
        ctx: &egui::Context,
        title: &str,
        artist: &str,
        source: Option<Track<'_>>,
        manual: bool,
    ) {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.pending = Some(Pending {
            rx,
            cancel: cancel.clone(),
        });
        self.user_lookup = manual;
        self.status.clear();
        let ctx = ctx.clone();
        let (title, artist) = (title.to_owned(), artist.to_owned());
        let duration = self.duration;
        let video = source.as_ref().and_then(|s| s.video_id).map(str::to_owned);
        let cache = source.as_ref().and(self.checked_key.clone());
        let cache_only = source.is_some_and(|s| !s.online || self.plain.is_some());
        std::thread::spawn(move || {
            let mut cancelled = || cancel.load(Ordering::Relaxed);
            let shared = || {
                cache
                    .as_deref()
                    .and_then(dynamic_rust::cached_lyrics)
                    .and_then(rustamic_lrc)
            };
            let result = (|| {
                if let Some(text) = shared() {
                    return Ok(text);
                }
                if cache_only || cancelled() {
                    return Err(String::new());
                }
                let pairs = if manual {
                    vec![(title.trim(), artist.trim())]
                } else {
                    candidates(&title, &artist)
                };
                let mut result = Err("Cần tên bài và nghệ sĩ".to_owned());
                for &(a, b) in &pairs {
                    if cancelled() {
                        return Err(String::new());
                    }
                    result = lookup(a, b, duration, false);
                    if !matches!(&result,Err(e) if e==NO_MATCH) {
                        break;
                    }
                }
                if matches!(&result,Err(e) if e==NO_MATCH)
                    && !cancelled()
                    && let Some(&(a, b)) = pairs.first()
                {
                    result = lookup(a, b, duration, true);
                }
                let synced = result.as_ref().is_ok_and(|s| !s.starts_with(PLAIN));
                if !manual && !cancelled() && !synced {
                    if let Some(text) = shared() {
                        return Ok(text);
                    }
                    let lines = dynamic_rust::resolve_lyrics(
                        &title,
                        &artist,
                        duration.unwrap_or_default().as_secs_f64(),
                        video.as_deref(),
                        &mut cancelled,
                    );
                    if let Some(text) = rustamic_lrc(lines) {
                        return Ok(text);
                    }
                }
                result
            })();
            if tx.send(result).is_ok() {
                ctx.request_repaint();
            }
        });
    }
    fn parse(text: &str) -> Self {
        if let Some(plain) = text.strip_prefix(PLAIN) {
            return Self {
                plain: Some(plain.to_owned()),
                ..Default::default()
            };
        }
        let mut lines = Vec::new();
        let mut offset = 0i64;
        for raw in text.trim_start_matches('\u{feff}').lines() {
            let mut rest = raw.trim();
            let mut times = vec![];
            while let Some((tag, tail)) = rest.strip_prefix('[').and_then(|s| s.split_once(']')) {
                if let Some(value) = tag.strip_prefix("offset:") {
                    offset = value.trim().parse().unwrap_or(0);
                }
                if let Some(t) = timestamp(tag) {
                    times.push(t);
                }
                rest = tail.trim_start();
                if times.len() == 32 {
                    break;
                }
            }
            for ms in times {
                lines.push((ms, rest.to_owned()));
            }
            if lines.len() >= 10000 {
                break;
            }
        }
        lines.sort_by_key(|l| l.0);
        for line in &mut lines {
            line.0 = line.0.saturating_add_signed(offset.saturating_neg());
        }
        Self {
            lines,
            ..Default::default()
        }
    }
    pub fn load(&mut self, path: &Path, db: &crate::library::Library) {
        let mut text = String::new();
        let open = self.open;
        *self = match std::fs::File::open(path.with_extension("lrc"))
            .and_then(|f| f.take(512 * 1024).read_to_string(&mut text))
        {
            Ok(_) => Self::parse(&text),
            Err(_) => Self::default(),
        };
        self.restore(path.to_str().unwrap_or_default(), db);
        self.open = open;
    }
    pub fn restore(&mut self, key: &str, db: &crate::library::Library) {
        let open = self.open;
        match db.lyric_state(key) {
            Ok((cached, delay)) => {
                if self.lines.is_empty() {
                    if let Some(text) = cached {
                        *self = Self::parse(&text);
                    }
                }
                self.delay = delay.clamp(-30000, 30000);
            }
            Err(e) => self.status = e.to_string(),
        }
        self.open = open;
    }
    fn active(&self, ms: u64) -> Option<usize> {
        self.lines
            .partition_point(|l| l.0.saturating_add_signed(self.delay) <= ms)
            .checked_sub(1)
    }
    pub fn render(
        &mut self,
        ui: &mut egui::Ui,
        position: Duration,
        accent: egui::Color32,
        desktop: bool,
        cinema: bool,
        glow: bool,
    ) -> Option<Duration> {
        if let Some(plain) = &self.plain {
            egui::ScrollArea::vertical()
                .id_salt(("plain", plain.len()))
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(plain).size(if cinema { 23. } else { 17. }))
                            .wrap(),
                    );
                });
            return None;
        }
        let active = self.active(position.as_millis() as u64);
        if !desktop || self.manual {
            ui.horizontal(|ui| {
                if !desktop {
                    ui.heading("Lời bài hát");
                }
                if self.manual && ui.button("Theo bài hát").clicked() {
                    self.manual = false;
                    self.highlighted = None;
                }
            });
            ui.separator();
        }
        if self.lines.is_empty() {
            ui.label("Đặt tệp .lrc cùng tên cạnh bài nhạc để xem lời đồng bộ.");
            return None;
        }
        let mut seek = None;
        if ui.rect_contains_pointer(ui.available_rect_before_wrap())
            && ui.input(|i| i.raw_scroll_delta.y != 0.)
        {
            self.manual = true;
        }
        let padding = if desktop {
            (ui.available_height() * 0.5 - 20.).max(0.)
        } else {
            0.
        };
        egui::ScrollArea::vertical()
            .id_salt(("lyrics", self.lines.first()))
            .show(ui, |ui| {
                ui.add_space(padding);
                for (i, (ms, line)) in self.lines.iter().enumerate() {
                    let selected = active == Some(i);
                    let text = RichText::new(if line.is_empty() { "···" } else { line }).size(21.);
                    let text = if desktop {
                        text.font(egui::FontId::new(
                            if cinema {
                                if selected { 29. } else { 22. }
                            } else if selected {
                                19.
                            } else {
                                15.5
                            },
                            egui::FontFamily::Name(if selected { "bold" } else { "medium" }.into()),
                        ))
                    } else {
                        text
                    };
                    let halo = ui.painter().add(egui::Shape::Noop);
                    let response = ui.add(
                        egui::Label::new(if selected {
                            text.strong()
                                .color(if cinema { egui::Color32::WHITE } else { accent })
                        } else {
                            if cinema && active.is_some_and(|a| a.abs_diff(i) > 1) {
                                text.color(egui::Color32::from_white_alpha(115))
                            } else {
                                text.weak()
                            }
                        })
                        .wrap()
                        .sense(egui::Sense::click()),
                    );
                    if glow && selected {
                        let shadow = egui::epaint::Shadow {
                            offset: [0, 0],
                            blur: 32,
                            spread: 1,
                            color: egui::Color32::from_rgba_unmultiplied(
                                accent.r(),
                                accent.g(),
                                accent.b(),
                                58,
                            ),
                        };
                        ui.painter().set(halo, shadow.as_shape(response.rect, 15));
                    }
                    if response.clicked() {
                        seek = Some(Duration::from_millis(ms.saturating_add_signed(self.delay)));
                        self.manual = false;
                    }
                    if !self.manual
                        && active != self.highlighted
                        && (selected || (active.is_none() && i == 0))
                    {
                        response.scroll_to_me(Some(egui::Align::Center));
                    }
                    ui.add_space(if desktop { 18. } else { 12. });
                }
                ui.add_space(padding);
            });
        self.highlighted = active;
        seek
    }
}
#[test]
fn cached_lyrics_and_sidecar_priority() {
    let mut db =
        crate::library::Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let path = std::env::temp_dir().join(format!("meowsic-test-lyrics-{}.wav", std::process::id()));
    db.import(std::slice::from_ref(&path)).unwrap();
    db.save_lyrics(path.to_str().unwrap(), Some("[00:01]Cache"), 250)
        .unwrap();
    let mut l = Lyrics::default();
    l.load(&path, &db);
    assert_eq!(l.active(1249), None);
    assert_eq!(l.active(1250), Some(0));
    assert_eq!(l.lines[0].1, "Cache");
    let sidecar = path.with_extension("lrc");
    use std::io::Write;
    std::fs::File::create_new(&sidecar)
        .unwrap()
        .write_all(b"[00:02]Local")
        .unwrap();
    l.load(&path, &db);
    std::fs::remove_file(sidecar).unwrap();
    assert_eq!(l.lines[0].1, "Local");
    assert_eq!(l.active(2250), Some(0));
}
#[test]
fn match_online_synced_only() {
    let body=br#"[{"trackName":"Rain","artistName":"Wrong","syncedLyrics":"[00:02]a"},{"trackName":"Rain","artistName":"Echo","syncedLyrics":"[00:01]b"}]"#;
    assert_eq!(
        select_lyrics(body, "rain", "Echo", None).unwrap(),
        "[00:01]b"
    );
    assert!(select_lyrics(body, "Rain", "Other", None).is_err());
    assert!(select_lyrics(b"{}", "Rain", "Echo", None).is_err());
}
#[test]
#[ignore = "requires LRCLIB network access"]
fn online_probe() {
    let text = lookup("Yellow", "Coldplay", None, false).unwrap();
    let count = Lyrics::parse(&text).lines.len();
    println!("LRCLIB synced lines: {count}");
    assert!(count > 5);
}
#[test]
fn click_line_returns_its_timestamp() {
    use egui::{Event, Modifiers, PointerButton};
    let ctx = egui::Context::default();
    let mut lyrics = Lyrics::parse("[00:02.30]Lời đầu");
    let mut result = None;
    for down in [None, Some(true), Some(false)] {
        let mut input = egui::RawInput::default();
        let pos = egui::pos2(20., 51.);
        input.events.push(Event::PointerMoved(pos));
        if let Some(pressed) = down {
            input.events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                result = lyrics.render(ui, Duration::ZERO, egui::Color32::RED, false, false, false);
            });
        });
    }
    assert_eq!(result, Some(Duration::from_millis(2300)));
}
#[test]
fn sync_forward_backward_and_offsets() {
    let l =
        Lyrics::parse("\u{feff}[ar:Vũ]\n[00:04.25][00:01.100]Mưa\n[00:02.5]Nắng\n[offset:+100]");
    assert_eq!(l.active(999), None);
    assert_eq!(l.active(1000), Some(0));
    assert_eq!(l.active(4150), Some(2));
    assert_eq!(l.active(2400), Some(1));
    assert_eq!(l.lines[1].1, "Nắng");
    assert_eq!(Lyrics::parse("[offset:-450]\n[00:00]Đêm").lines[0].0, 450);
    assert_eq!(timestamp("01:60.0"), None);
}
#[test]
fn matches_channel_upload_by_artist_and_duration() {
    let pairs = candidates(
        "[Lyrics] Tìm Chốn – Kingle x Bảo Châu | Audio",
        "Music Channel",
    );
    assert_eq!(pairs[0], ("Tìm Chốn", "Kingle"));
    let rows = serde_json::json!([
        {"trackName":"Tim Chon","artistName":"Kingle","duration":232,"syncedLyrics":"[00:02]wrong"},
        {"trackName":"Tìm Chốn","artistName":"Kingle, Bảo Châu","duration":220,"syncedLyrics":"[00:01]correct"},
        {"trackName":"Tim Chon","artistName":"Kingle","duration":219,"plainLyrics":"plain"}
    ]);
    let text = select_lyrics(
        rows.to_string().as_bytes(),
        "Tim Chon",
        "Kingle",
        Some(Duration::from_secs(219)),
    )
    .unwrap();
    assert_eq!(text, "[00:01]correct");
    let plain = select_lyrics(
        serde_json::json!([rows[2]]).to_string().as_bytes(),
        "Tim Chon",
        "Kingle",
        None,
    )
    .unwrap();
    let l = Lyrics::parse(&plain);
    assert_eq!(l.plain.as_deref(), Some("plain"));
    assert!(l.active(500).is_none());
}

#[cfg(test)]
const MV: &str = "Hngle - Tìm em ft. Bảo Anh | Official Music Video";
#[cfg(test)]
const CHANNEL: &str = "HNGLE / hưng lê";

#[test]
fn channel_alias_and_guest_do_not_reverse_song_and_artist() {
    assert_eq!(candidates(MV, CHANNEL), [("Tìm em", "Hngle")]);
    let rows = serde_json::json!([
        {"trackName":"Tìm em","artistName":"Other","duration":273,"syncedLyrics":"[00:01]wrong"},
        {"trackName":"Tìm em (Live)","artistName":"Hngle","duration":273,"syncedLyrics":"[00:01]live"},
        {"trackName":"Tìm Em (cùng với Bảo Anh)","artistName":"Hngle","duration":275,"syncedLyrics":"[00:01]correct"}
    ]);
    assert_eq!(
        select_lyrics(
            rows.to_string().as_bytes(),
            "Tìm em",
            "Hngle",
            Some(Duration::from_secs(273))
        )
        .unwrap(),
        "[00:01]correct"
    );
}

#[test]
fn rustamic_live_recovers_after_miss_and_ignores_other_versions() {
    let ctx = egui::Context::default();
    let db = crate::Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let island = crate::island::Island::default();
    let key = dynamic_rust::media_lyrics_key(MV, CHANNEL, 273.);
    let mut lyrics = Lyrics {
        duration: Some(Duration::from_secs(273)),
        checked_key: Some(key.clone()),
        status: NO_MATCH.into(),
        delay: -125,
        ..Default::default()
    };
    let path = "https://example.com/song";
    let track = || Track {
        title: MV,
        artist: CHANNEL,
        path,
        online: true,
        video_id: None,
    };
    let send = |key: &str| {
        let packet = serde_json::json!([key,[{"time_secs":63.789,"text":"Đồng bộ"}]]);
        island.feed_lyrics(format!("invalid\n{packet}\n").as_bytes());
    };
    send(&dynamic_rust::media_lyrics_key(MV, CHANNEL, 275.));
    lyrics.follow(&ctx, track(), &island, &db);
    assert!(lyrics.is_empty());
    send(&key);
    lyrics.follow(&ctx, track(), &island, &db);
    assert!(lyrics.status.is_empty());
    assert_eq!(lyrics.lines, [(63789, "Đồng bộ".into())]);
    assert_eq!(
        db.lyric_state(path).unwrap(),
        (Some("[01:03.789]Đồng bộ\n".into()), -125)
    );
    assert!(island.take_lyrics(&key).is_none());
}

#[test]
#[ignore = "requires the local Rustamic cache for the reported Hngle MV"]
fn rustamic_hngle_probe() {
    use eframe::App;
    let key = dynamic_rust::media_lyrics_key(MV, CHANNEL, 273.);
    let lines = dynamic_rust::cached_lyrics(&key).expect("Rustamic cache miss");
    assert!(lines.len() > 20);
    let ctx = egui::Context::default();
    let db = crate::Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let mut app = crate::Meowsic::from_library(&ctx, db).unwrap();
    app.view = crate::View::Library;
    app.prefs.lyrics = true;
    app.pc.cinema = true;
    let song: crate::youtube::Video = serde_json::from_value(serde_json::json!({
        "id":"testfixture","title":MV,"artist":CHANNEL,"source":"YouTube","duration":"4:33"
    }))
    .unwrap();
    let path = song.url();
    app.preview = Some(crate::online::Preview::fixture(song));
    app.art.title = MV.into();
    app.art.artist = CHANNEL.into();
    app.audio.duration = Some(Duration::from_secs(273));
    app.lyrics.delay = 250;
    let mut frame = eframe::Frame::_new_kittest();
    let mut drawn = false;
    for _ in 0..100 {
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280., 800.),
                )),
                ..Default::default()
            },
            |ctx| app.update(ctx, &mut frame),
        );
        if out.shapes.iter().any(|s| {
            matches!(&s.shape,egui::Shape::Text(t)
            if lines.iter().any(|l| !l.text.is_empty() && t.galley.text() == l.text))
        }) {
            drawn = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(drawn, "Cinema should render a line from the cache");
    let mut restored = Lyrics::default();
    restored.restore(&path, &app.db);
    assert_eq!(restored.delay, 250);
    assert_eq!(restored.lines.len(), lines.len());
    assert!(restored.lines.iter().zip(&lines).all(|((ms, text), l)| *ms
        == (l.time_secs * 1000.).round() as u64
        && text == l.text.trim()));
    println!("Cinema and SQLite verified {} timed lines", lines.len());
}
