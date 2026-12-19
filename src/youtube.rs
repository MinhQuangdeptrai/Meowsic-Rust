use eframe::egui;
use serde_json::{Value, json};
use std::{io::Read, sync::mpsc, time::Duration};

mod covers;
mod home;
pub(crate) use home::Home;
pub(crate) use home::discovery::{eligible, identity};
mod playback;
pub(crate) mod progressive;
pub(crate) mod radio;
pub(crate) use playback::{Stream, stream};
use std::sync::{Arc, OnceLock};
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Video {
    #[serde(skip)]
    cover: Arc<OnceLock<Option<Vec<u8>>>>,
    thumbnail: Option<String>,
    pub id: String,
    pub title: String,
    pub artist: String,
    pub(crate) duration: String,
    pub source: Source,
}
#[derive(Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum Source {
    #[default]
    YouTube,
    SoundCloud,
    TikTok,
}
impl Video {
    pub(crate) fn is_vpop(&self) -> bool {
        crate::vpop::matches(&self.title, &self.artist)
    }

    pub fn short_song(&self) -> bool {
        let parts: Option<Vec<u64>> = self
            .duration
            .split(':')
            .map(|p| p.trim().parse::<u64>().ok())
            .collect();
        parts.is_some_and(|v| {
            !v.is_empty()
                && v.len() <= 3
                && v.iter().skip(1).all(|s| *s < 60)
                && v.iter()
                    .try_fold(0u64, |sum, n| sum.checked_mul(60)?.checked_add(*n))
                    .is_some_and(|s| s > 0 && s < 360)
        })
    }
    pub fn url(&self) -> String {
        match self.source {
            Source::YouTube => format!("https://www.youtube.com/watch?v={}", self.id),
            Source::SoundCloud => format!("https://soundcloud.com/{}", self.id),
            Source::TikTok => format!("https://www.tiktok.com/{}", self.id),
        }
    }
}
fn display_text(value: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    value.nfkc().collect()
}
fn text(v: &Value) -> String {
    if let Some(s) = v["simpleText"].as_str() {
        return s.trim().into();
    }
    v["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["text"].as_str())
        .collect::<String>()
        .trim()
        .into()
}
fn collect(v: &Value, out: &mut Vec<Video>) {
    if out.len() >= 40 {
        return;
    }
    match v {
        Value::Array(a) => {
            for item in a {
                collect(item, out)
            }
        }
        Value::Object(o) => {
            if let Some(r) = o.get("videoRenderer") {
                let Some(id) = r["videoId"].as_str() else {
                    return;
                };
                let duration = text(&r["lengthText"]);
                let title = display_text(&text(&r["title"]));
                if id.len() != 11
                    || !id
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
                    || title.is_empty()
                    || !duration.contains(':')
                    || out.iter().any(|t| t.id == id)
                {
                    return;
                }
                let mut artist = text(&r["ownerText"]);
                if artist.is_empty() {
                    artist = text(&r["longBylineText"]);
                }
                out.push(Video {
                    cover: Default::default(),
                    thumbnail: None,
                    source: Source::YouTube,
                    id: id.into(),
                    title,
                    artist: display_text(&artist),
                    duration,
                });
            } else {
                for child in o.values() {
                    collect(child, out)
                }
            }
        }
        _ => {}
    }
}
fn search(q: &str) -> Result<Vec<Video>, String> {
    youtube_page(q, None).map(|p| p.0)
}
fn continuation(v: &Value) -> Option<String> {
    if let Some(s) = v
        .pointer("/continuationItemRenderer/continuationEndpoint/continuationCommand/token")
        .and_then(Value::as_str)
    {
        return Some(s.to_owned());
    }
    match v {
        Value::Object(o) => o.values().find_map(continuation),
        Value::Array(a) => a.iter().rev().find_map(continuation),
        _ => None,
    }
}
fn youtube_page(q: &str, token: Option<&str>) -> Result<(Vec<Video>, Option<String>), String> {
    let mut body = json!({"context":{"client":{"clientName":"WEB","clientVersion":"2.20260805.01.00","hl":"vi","gl":"VN"}},"query":q,"params":"EgIQAQ%3D%3D"});
    if let Some(t) = token {
        body = json!({"context":body["context"],"continuation":t});
    }
    let response = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(12))
        .https_only(true)
        .build()
        .map_err(|e| e.to_string())?
        .post("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header("Content-Type", "application/json")
        .header("Accept-Language", "vi-VN,vi;q=0.9")
        .body(body.to_string())
        .send()
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    response
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 8 * 1024 * 1024 {
        return Err("Kết quả quá lớn".into());
    }
    let data: Value =
        serde_json::from_slice(&bytes).map_err(|_| "Phản hồi YouTube không hợp lệ")?;
    let mut list = Vec::new();
    let results = if token.is_some() {
        &data["onResponseReceivedCommands"]
    } else {
        &data["contents"]
    };
    collect(results, &mut list);
    Ok((list, continuation(results)))
}
fn soundcloud_results(html: &str) -> Vec<Video> {
    let mut list = Vec::<Video>::new();
    for row in html.split("<h2><a href=\"/").skip(1) {
        let Some((id, content)) = row.split_once("\">") else {
            continue;
        };
        let Some((artist, slug)) = id.split_once('/') else {
            continue;
        };
        if [artist, slug].iter().any(|s| {
            s.is_empty()
                || !s
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        }) || list.iter().any(|v| v.id == id)
        {
            continue;
        }
        let Some((raw, _)) = content.split_once("</a>") else {
            continue;
        };
        if raw.trim().is_empty() || raw.contains('<') {
            continue;
        }
        let title = raw
            .trim()
            .replace("&#39;", "'")
            .replace("&quot;", "\"")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&");
        list.push(Video {
            cover: Default::default(),
            thumbnail: None,
            source: Source::SoundCloud,
            id: id.into(),
            artist: format!("@{artist}"),
            title,
            duration: String::new(),
        });
        if list.len() == 40 {
            break;
        }
    }
    list
}
fn expand_link(input: &str, domain: &'static str) -> Result<reqwest::Url, String> {
    let mut url = reqwest::Url::parse(input).map_err(|_| "Liên kết không hợp lệ")?;
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(8))
        .user_agent("Mozilla/5.0")
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Không khởi tạo được kết nối")?;
    for _ in 0..5 {
        let host = url.host_str().unwrap_or("");
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
            || !(host == domain || host.ends_with(&format!(".{domain}")))
        {
            return Err("Liên kết không đúng nguồn".into());
        }
        let short = matches!(
            host,
            "vm.tiktok.com" | "vt.tiktok.com" | "on.soundcloud.com"
        ) || url.path().starts_with("/t/");
        if !short {
            return Ok(url);
        }
        let r = client
            .get(url.clone())
            .send()
            .map_err(|_| "Không mở được link rút gọn")?;
        url = r
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| url.join(s).ok())
            .ok_or("Hãy dán liên kết đầy đủ")?;
    }
    Err("Liên kết chuyển hướng quá nhiều lần".into())
}
fn soundcloud(q: &str) -> Result<Vec<Video>, String> {
    if q.contains("://") {
        let url = expand_link(q, "soundcloud.com")?;
        let id = url.path().trim_matches('/');
        if !matches!(
            url.host_str(),
            Some("soundcloud.com" | "www.soundcloud.com" | "m.soundcloud.com")
        ) || id.split('/').count() != 2
            || id.split('/').any(|s| {
                s.is_empty()
                    || !s
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            })
        {
            return Err("Dán link một bài SoundCloud công khai".into());
        }
        let link = format!("https://soundcloud.com/{id}");
        let data: Value = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .ok()
            .and_then(|c| {
                c.get("https://soundcloud.com/oembed")
                    .query(&[("format", "json"), ("url", &link)])
                    .send()
                    .ok()
            })
            .and_then(|r| serde_json::from_reader(r.take(131072)).ok())
            .unwrap_or_default();
        let (artist, slug) = id.split_once('/').unwrap();
        return Ok(vec![Video {
            id: id.into(),
            source: Source::SoundCloud,
            title: data["title"].as_str().unwrap_or(slug).to_owned(),
            artist: data["author_name"].as_str().unwrap_or(artist).to_owned(),
            cover: Default::default(),
            thumbnail: None,
            duration: String::new(),
        }]);
    }
    use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
    let rows = soundcloud_page(q)?;
    if !rows.is_empty() || q.is_ascii() {
        return Ok(rows);
    }
    let folded: String = q
        .to_lowercase()
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .map(|c| if c == 'đ' { 'd' } else { c })
        .collect();
    if folded == q || folded.trim().is_empty() {
        return Ok(rows);
    }
    soundcloud_page(&folded)
}
fn soundcloud_page(q: &str) -> Result<Vec<Video>, String> {
    let response = reqwest::blocking::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?
        .get("https://soundcloud.com/search/sounds")
        .query(&[("q", q)])
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|_| "Không tải được tìm kiếm SoundCloud")?;
    let mut html = String::new();
    response
        .take(2_097_153)
        .read_to_string(&mut html)
        .map_err(|_| "Không đọc được trang SoundCloud")?;
    if html.len() > 2_097_152 {
        return Err("Kết quả quá lớn".into());
    }
    Ok(soundcloud_results(&html))
}
fn tiktok_path(input: &str) -> Option<String> {
    let url = reqwest::Url::parse(input).ok()?;
    if url.scheme() != "https"
        || !matches!(
            url.host_str(),
            Some("www.tiktok.com" | "tiktok.com" | "m.tiktok.com")
        )
    {
        return None;
    }
    let path = url.path().trim_matches('/');
    let (author, id) = path.split_once("/video/")?;
    let user = author.strip_prefix('@')?;
    if user.is_empty()
        || !user
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.'))
        || !(15..=22).contains(&id.len())
        || !id.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some(path.to_owned())
}
fn tiktok(q: &str) -> Result<Vec<Video>, String> {
    if q.contains("://") {
        let id = tiktok_path(expand_link(q, "tiktok.com")?.as_str())
            .ok_or("Dùng link đầy đủ https://www.tiktok.com/@tên/video/mã")?;
        let url = format!("https://www.tiktok.com/{id}");
        let response = reqwest::blocking::Client::builder()
            .https_only(true)
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(|e| e.to_string())?
            .get("https://www.tiktok.com/oembed")
            .query(&[("url", url)])
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|_| "Không tải được thông tin TikTok")?;
        let data: Value = serde_json::from_reader(response.take(524288))
            .map_err(|_| "TikTok không trả thông tin video")?;
        if data["embed_type"] != "video"
            || data["embed_product_id"].as_str() != id.rsplit('/').next()
        {
            return Err("Không xác nhận được mã video TikTok".into());
        }
        let artist = data["author_name"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| id.split('/').next().unwrap_or_default())
            .to_string();
        let title = data["title"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Video TikTok")
            .to_owned();
        let mut post = Video {
            cover: Default::default(),
            thumbnail: data["thumbnail_url"].as_str().map(String::from),
            id,
            title,
            artist,
            duration: String::new(),
            source: Source::TikTok,
        };
        if let Some(length) = crate::direct::tiktok_duration(&post) {
            post.duration = crate::clock(length.as_secs());
        }
        return Ok(vec![post]);
    }
    let query = if q.to_lowercase().contains("tiktok") {
        q.to_owned()
    } else if q.to_lowercase().contains("nhạc") {
        format!("{q} TikTok")
    } else {
        format!("{q} nhạc TikTok")
    };
    combined(&query)
}
fn combined(query: &str) -> Result<Vec<Video>, String> {
    let (a, b) = std::thread::scope(|s| {
        let a = s.spawn(|| search(query));
        let b = soundcloud(query);
        (a.join().unwrap_or_else(|_| Err("YouTube lỗi".into())), b)
    });
    if a.is_err() && b.is_err() {
        return Err("Không tải được kết quả từ hai nguồn".into());
    }
    let mut yt = a.unwrap_or_default().into_iter();
    let mut sc = b.unwrap_or_default().into_iter();
    let mut list = Vec::new();
    while yt.len() + sc.len() > 0 {
        list.extend(yt.next());
        list.extend(sc.next());
    }
    Ok(list)
}

fn sc_page(q: &str, offset: usize) -> Result<(Vec<Video>, bool), String> {
    let rows = crate::direct::search_soundcloud(q, offset)?;
    let more = rows.len() >= 40;
    Ok((sc_tracks(&rows), more))
}
fn sc_tracks(rows: &[Value]) -> Vec<Video> {
    rows.iter()
        .filter_map(|row| {
            if row["streamable"] != true || row["policy"] == "BLOCK" {
                return None;
            }
            let artist = row["user"]["permalink"].as_str()?;
            let slug = row["permalink"].as_str()?;
            if [artist, slug].iter().any(|s| {
                s.is_empty()
                    || !s
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            }) {
                return None;
            }
            let secs = row["duration"].as_u64().unwrap_or(0) / 1000;
            Some(Video {
                cover: Default::default(),
                thumbnail: row["artwork_url"].as_str().map(str::to_owned),
                id: format!("{artist}/{slug}"),
                artist: row["user"]["username"]
                    .as_str()
                    .unwrap_or(artist)
                    .to_owned(),
                title: display_text(row["title"].as_str()?),
                duration: if secs > 0 {
                    format!("{}:{:02}", secs / 60, secs % 60)
                } else {
                    String::new()
                },
                source: Source::SoundCloud,
            })
        })
        .collect()
}
#[derive(Default, Clone)]
struct Pages {
    yt: Option<String>,
    sc: Option<usize>,
}
impl Pages {
    fn more(&self) -> bool {
        self.yt.is_some() || self.sc.is_some()
    }
    fn fetch(&self, q: &str) -> Result<(Vec<Video>, Self), String> {
        let (yt, sc) = std::thread::scope(|scope| {
            let y = scope.spawn(|| {
                self.yt
                    .as_ref()
                    .map(|t| youtube_page(q, (!t.is_empty()).then_some(t)))
            });
            let sc = self.sc.map(|n| {
                sc_page(q, n).or_else(|e| {
                    if n == 0 {
                        soundcloud(q).map(|rows| (rows, false))
                    } else {
                        Err(e)
                    }
                })
            });
            (y.join().unwrap_or_default(), sc)
        });
        let mut next = Self::default();
        let mut ys = Vec::new();
        let mut ss = Vec::new();
        let mut error = None;
        match yt {
            Some(Ok((rows, t))) => {
                ys = rows;
                next.yt = t.filter(|t| Some(t) != self.yt.as_ref());
            }
            Some(Err(e)) => error = Some(e),
            _ => {}
        }
        match sc {
            Some(Ok((rows, more))) => {
                ss = rows;
                if more {
                    next.sc = self.sc.map(|n| n + 40)
                }
            }
            Some(Err(e)) => error = Some(e),
            _ => {}
        }
        if ys.is_empty()
            && ss.is_empty()
            && let Some(e) = error
        {
            return Err(e);
        }
        let mut rows = Vec::new();
        let mut a = ys.into_iter();
        let mut b = ss.into_iter();
        while a.len() + b.len() > 0 {
            rows.extend(a.next());
            rows.extend(b.next());
        }
        Ok((rows, next))
    }
}
#[derive(Default)]
pub struct Search {
    pages: Pages,
    effective: String,
    source: Source,
    query: String,
    pending: Option<mpsc::Receiver<Result<(Vec<Video>, Pages), String>>>,
    list: Vec<Video>,
    covers: covers::Covers,
    status: String,
}
impl Search {
    pub fn submit(&mut self, ctx: &egui::Context, source: Source, query: String, mixed: bool) {
        self.source = source;
        self.query = query;
        self.status = "Đang tìm…".into();
        self.list.clear();
        self.covers = Default::default();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let q = self.query.trim().to_owned();
        let link = q.contains("://");
        let both = mixed || source == Source::TikTok && !link;
        self.effective =
            if source == Source::TikTok && !link && !q.to_lowercase().contains("tiktok") {
                format!("{q} nhạc TikTok")
            } else {
                q.clone()
            };
        self.pages = Pages {
            yt: (both || source == Source::YouTube).then(String::new),
            sc: (both || source == Source::SoundCloud && !link).then_some(0),
        };
        let pages = self.pages.clone();
        let query = self.effective.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = if pages.more() {
                pages.fetch(&query)
            } else {
                (if source == Source::SoundCloud {
                    soundcloud(&q)
                } else {
                    tiktok(&q)
                })
                .map(|v| (v, Pages::default()))
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    pub fn smoke_track(&self, id: &str) -> Option<Video> {
        self.list
            .iter()
            .find(|item| item.id == id)
            .or_else(|| self.list.first())
            .cloned()
    }
    pub fn smoke_ready(&self) -> bool {
        !self.list.is_empty()
            && self
                .covers
                .images
                .iter()
                .take(6)
                .filter(|t| t.is_some())
                .count()
                >= self.list.len().min(4)
    }
    pub(crate) fn short_results(&self) -> Vec<Video> {
        self.list
            .iter()
            .filter(|v| v.short_song())
            .cloned()
            .collect()
    }
    pub(crate) fn play(
        &self,
        ctx: egui::Context,
        download: &mut crate::online::Download,
        v: Video,
    ) {
        download.play_list(ctx, v, &self.list);
    }
    pub fn results(
        &mut self,
        ui: &mut egui::Ui,
        download: &mut crate::online::Download,
        current: Option<&Video>,
        liked: impl Fn(&Video) -> bool,
        export: Option<&str>,
    ) -> Option<(crate::ui::search::Action, Video)> {
        use crate::ui::search::{self, Action};
        let mut choice = None;
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Ok((rows, next))) => {
                    self.pending = None;
                    self.pages = next;
                    let old = self.list.len();
                    for item in rows {
                        if !self
                            .list
                            .iter()
                            .any(|v| v.source == item.source && v.id == item.id)
                        {
                            self.list.push(item);
                        }
                    }
                    self.status = format!("{} kết quả", self.list.len());
                    if self.list.len() > old {
                        self.covers.grow(self.list.len());
                        if old == 0 {
                            self.covers.request(ui.ctx(), &self.list, 0);
                        }
                    }
                }
                Ok(Err(e)) => {
                    self.pending = None;
                    self.status = e;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pages = Pages::default();
                    self.pending = None;
                }
                _ => {}
            }
        }
        self.covers.poll();

        let mut more = false;
        if let Some(first) = self.list.first() {
            let (play, load) = search::heading(
                ui,
                &self.query,
                self.list.len(),
                self.pages.more() && self.pending.is_none(),
            );
            more = load;
            if play {
                choice = Some((Action::All, first.clone()));
            }
        }
        let status = self.list.is_empty() || self.status != format!("{} kết quả", self.list.len());
        if status || self.pending.is_some() || download.preview_pending() {
            ui.horizontal(|ui| {
                if status {
                    ui.weak(&self.status);
                }
                if self.pending.is_some() {
                    ui.spinner();
                }
                if download.preview_pending() {
                    ui.label("Đang chuẩn bị phát…");
                    download.cancel_button(ui);
                }
            });
        }

        if self.source == Source::TikTok && !self.query.contains("://") {
            ui.weak("Dán link video để nghe trực tiếp từ TikTok. Từ khóa gợi ý nhạc trên YouTube và SoundCloud.");
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt(("online", &self.query))
            .show(ui, |ui| {
                for (i, item) in self.list.iter().enumerate() {
                    let (row, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 64.),
                        egui::Sense::hover(),
                    );
                    if !ui.is_rect_visible(row) {
                        continue;
                    }
                    self.covers.request(ui.ctx(), &self.list, i);
                    let selected =
                        current.is_some_and(|v| v.source == item.source && v.id == item.id);
                    let flags = search::Row {
                        index: i,
                        video: item,
                        selected,
                        liked: liked(item),
                        downloading: export.is_some_and(|key| key == item.url()),
                        cover: self.covers.images[i].as_ref(),
                    };
                    if let Some(action) = search::row(ui, row, flags) {
                        choice = Some((action, item.clone()));
                    }
                }
                if !self.list.is_empty() && self.pages.more() {
                    ui.vertical_centered(|ui| {
                        if self.pending.is_some() {
                            ui.spinner();
                        } else if ui.button("Xem thêm kết quả").clicked() {
                            more = true;
                        }
                    });
                }
            });
        if more {
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            let ctx = ui.ctx().clone();
            let pages = self.pages.clone();
            let q = self.effective.clone();
            std::thread::spawn(move || {
                let _ = tx.send(pages.fetch(&q));
                ctx.request_repaint();
            });
        }
        choice
    }
}
#[test]
fn tiktok_full_links_only() {
    assert_eq!(
        tiktok_path("https://www.tiktok.com/@scout2015/video/6718335390845095173?lang=en")
            .as_deref(),
        Some("@scout2015/video/6718335390845095173")
    );
    assert!(
        tiktok_path("https://tiktok.com.example.org/@name/video/6718335390845095173").is_none()
    );
    assert!(tiktok_path("https://www.tiktok.com/@name/video/abc").is_none());
}
#[test]
#[ignore = "requires public TikTok oEmbed"]
fn tiktok_probe() {
    let rows = tiktok("https://www.tiktok.com/@scout2015/video/6718335390845095173").unwrap();
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].artist.is_empty());
    println!("TikTok public video resolved");
}
#[test]
#[ignore = "requires online search"]
fn mixed_probe() {
    let rows = tiktok("Nhạc Việt").unwrap();
    let yt = rows.iter().filter(|v| v.source == Source::YouTube).count();
    let sc = rows.len() - yt;
    println!("TikTok music search: yt={yt}, sc={sc}");
    assert!(yt > 0 && sc > 0);
}
#[test]
fn soundcloud_track_links_only() {
    let html = r#"<h2><a href="/artist/song">A &amp; B</a></h2><h2><a href="/artist/song">duplicate</a></h2><h2><a href="//example.org/track">wrong</a></h2><h2><a href="/artist/sets/playlist">playlist</a></h2>"#;
    let found = soundcloud_results(html);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].title, "A & B");
    assert_eq!(found[0].url(), "https://soundcloud.com/artist/song");
}
#[test]
#[ignore = "requires public SoundCloud access"]
fn soundcloud_probe() {
    let list = soundcloud("Coldplay Yellow").unwrap();
    println!("SoundCloud hits: {}", list.len());
    assert!(list[0].image(128).is_some(), "No SoundCloud cover");
    assert!(
        list.iter()
            .any(|v| v.title.to_lowercase().contains("yellow"))
    );
}
#[test]
fn dedup_and_ignore_live() {
    let video = json!({"videoRenderer":{"videoId":"abc123_456-","title":{"runs":[{"text":"Mưa"},{"text":" rơi"}]},"lengthText":{"simpleText":"4:12"},"ownerText":{"simpleText":"Echo"}}});
    let mut list = vec![];
    collect(
        &json!([video,video,{"videoRenderer":{"videoId":"abcdefghijk","title":{"simpleText":"Live"}}}]),
        &mut list,
    );
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].title, "Mưa rơi");
    assert_eq!(list[0].url(), "https://www.youtube.com/watch?v=abc123_456-");
}
#[test]
#[ignore = "requires YouTube access"]
fn youtube_probe() {
    let list = search("Coldplay Yellow").unwrap();
    println!("YouTube hits: {}", list.len());
    assert!(
        list.iter()
            .any(|v| v.title.to_lowercase().contains("yellow"))
    );
}

#[test]
#[ignore = "live YouTube search, cover CDN and Windows audio device"]
fn click_result_plays_in_meowsic() {
    use eframe::App;
    use egui::{Event, Pos2, Rect, vec2};
    let ctx = egui::Context::default();
    let db = crate::Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let mut app = crate::Meowsic::from_library(&ctx, db).unwrap();
    let mut frame = eframe::Frame::_new_kittest();
    app.volume = 0.;
    app.view = crate::View::Youtube;
    app.query = "Coldplay Yellow".into();
    app.youtube
        .submit(&ctx, Source::YouTube, app.query.clone(), false);
    let mut draw = |app: &mut crate::Meowsic, events| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1380., 860.))),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| app.update(ctx, &mut frame));
        assert!(
            !out.platform_output
                .commands
                .iter()
                .any(|c| matches!(c, egui::OutputCommand::OpenUrl(_)))
        );
        out.shapes
    };
    let start = std::time::Instant::now();
    let wait = || {
        assert!(start.elapsed() < Duration::from_secs(85));
        std::thread::sleep(Duration::from_millis(45));
    };
    while app.youtube.pending.is_some() {
        wait();
        draw(&mut app, vec![]);
    }
    assert!(!app.youtube.list.is_empty(), "{}", app.youtube.status);
    let title = app.youtube.list[0].title.clone();
    println!("Selected {title}");
    let shapes = draw(&mut app, vec![]);
    let pos = shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == title => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("visible search result");
    let shapes = draw(&mut app, vec![Event::PointerMoved(pos)]);
    let plus = shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t)
                if t.galley.text() == "+"
                    && (t.visual_bounding_rect().center().y - pos.y).abs() < 30. =>
            {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("hovered result offers playlist action");
    for pressed in [true, false] {
        draw(
            &mut app,
            vec![
                Event::PointerMoved(plus),
                Event::PointerButton {
                    pos: plus,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    assert!(!app.download.busy());
    draw(&mut app, vec![]);
    let shapes = draw(&mut app, vec![]);
    let close = shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Đóng" => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("playlist picker opened");
    for pressed in [true, false] {
        draw(
            &mut app,
            vec![
                Event::PointerMoved(close),
                Event::PointerButton {
                    pos: close,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    // Let egui release the modal layer before clicking the underlying result.
    draw(&mut app, vec![]);
    draw(&mut app, vec![Event::PointerMoved(pos)]);
    let shapes = draw(&mut app, vec![]);
    assert!(
        !shapes
            .iter()
            .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="Đóng")),
        "picker should close on cancel"
    );
    assert!(app.db.songs().unwrap().is_empty());
    for pressed in [true, false] {
        draw(
            &mut app,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    assert!(app.download.preview_pending());
    while app.download.busy() {
        wait();
        draw(&mut app, vec![]);
    }
    assert!(app.error.is_empty(), "{}", app.error);
    assert_eq!(app.preview.as_ref().unwrap().label, title);
    while app.art.texture.is_none() && start.elapsed() < Duration::from_secs(20) {
        wait();
        draw(&mut app, vec![]);
    }
    assert!(app.youtube.covers.images[0].is_some());
    assert!(app.art.texture.is_some() && app.art.palette.is_some());
    assert_eq!(app.art.title, title);
    let p = app.audio.player.as_ref().unwrap();
    std::thread::sleep(Duration::from_millis(400));
    let pos = p.get_pos();
    assert!(pos > Duration::from_millis(100));
    p.try_seek(Duration::from_secs(15)).unwrap();
    std::thread::sleep(Duration::from_millis(220));
    println!(
        "Cover {:?}, duration {:?}, play {pos:?}, seek {:?}, elapsed {:?}",
        app.art.texture.as_ref().unwrap().size(),
        app.audio.duration,
        p.get_pos(),
        start.elapsed()
    );
    assert!((15000..16500).contains(&p.get_pos().as_millis()));
    app.pc.show_queue();
    let rows = draw(&mut app, vec![]);
    assert!(rows.iter().any(
        |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().starts_with("YouTube · 1 /"))
    ));
    draw(
        &mut app,
        vec![Event::Key {
            key: egui::Key::L,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    while app.lyrics.is_empty() && start.elapsed() < Duration::from_secs(35) {
        wait();
        draw(&mut app, vec![]);
    }
    assert!(
        !app.lyrics.is_empty(),
        "opening the lyrics panel should fetch the selected song"
    );
    let key = app.preview.as_ref().unwrap().video.as_ref().unwrap().url();
    assert!(app.db.lyric_state(&key).unwrap().0.is_some());
    println!("YouTube queue, lyrics panel and per-song cache OK");
}
#[test]
fn styled_playlist_title_is_readable() {
    assert_eq!(
        display_text("𝐏𝐥𝐚𝐲𝐥𝐢𝐬𝐭 indie chill cùng MCK"),
        "Playlist indie chill cùng MCK"
    );
}
#[test]
#[ignore = "network test of long M4A playback"]
fn indie_mix_probe() {
    use rodio::Source;
    for id in ["NCQDC9e2j44", "hSqkYC4BeKc", "10PaigSiCKE", "8UjJBh_GO2k"] {
        let dir = Arc::new(tempfile::tempdir().unwrap());
        let track = progressive::Track::open(
            id,
            Stream::Audio,
            &std::sync::atomic::AtomicBool::new(false),
            dir,
        )
        .unwrap()
        .unwrap();
        let duration = track.duration();
        let (mut source, clock) = progressive::Buffered::start(track.clone());
        if id == "8UjJBh_GO2k" {
            assert!(track.size > 100 * 1024 * 1024);
        }
        assert!(duration > Duration::from_secs(1500));
        source.try_seek(duration / 2).unwrap();
        let now = std::time::Instant::now();
        while clock.position() < duration / 2 + Duration::from_millis(500) {
            for _ in 0..2048 {
                assert!(source.next().is_some(), "{:?}", clock.error());
            }
            if clock.waiting() {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(now.elapsed().as_secs() < 40);
        }
        println!(
            "{id}: {} / {} bytes, seek {:?} of {duration:?}",
            track.bytes(),
            track.size,
            clock.position()
        );
        assert!(track.bytes() < 1024 * 1024);
    }
}
#[test]
#[ignore = "live YouTube prefetch, Windows audio and playback controls"]
fn stream_queue_probe() {
    use eframe::App;
    let ctx = egui::Context::default();
    let db = crate::Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let mut app = crate::Meowsic::from_library(&ctx, db).unwrap();
    app.volume = 0.;
    let list = ["hSqkYC4BeKc", "NCQDC9e2j44"].map(|id| Video {
        id: id.into(),
        artist: String::new(),
        title: "Indie Chill".into(),
        duration: "4:00".into(),
        source: Source::YouTube,
        thumbnail: None,
        cover: Default::default(),
    });
    app.download.play_list(ctx.clone(), list[0].clone(), &list);
    let mut frame = eframe::Frame::_new_kittest();
    let start = std::time::Instant::now();
    let mut pump = |app: &mut crate::Meowsic| {
        std::thread::sleep(Duration::from_millis(40));
        let _ = ctx.run(Default::default(), |ctx| app.update(ctx, &mut frame));
        assert!(app.error.is_empty(), "{}", app.error);
        assert!(start.elapsed().as_secs() < 70);
    };
    while app.download.busy() {
        pump(&mut app);
    }
    let p = app.audio.player.as_ref().unwrap();
    p.pause();
    p.try_seek(Duration::from_secs(1800)).unwrap();
    assert_eq!(p.get_pos(), Duration::from_secs(1800));
    p.play();
    app.effects.enabled = true;
    app.effects.normalize = true;
    app.audio.effects(true, &app.effects.gains, true);
    while app.download.cached("NCQDC9e2j44").is_none() {
        pump(&mut app);
    }
    let prepared = app.download.cached("NCQDC9e2j44").unwrap().stream.unwrap();
    println!("Prefetched {} of {}", prepared.bytes(), prepared.size);
    let end = app.audio.duration.unwrap();
    app.audio
        .player
        .as_ref()
        .unwrap()
        .try_seek(end - Duration::from_secs(1))
        .unwrap();
    while app
        .preview
        .as_ref()
        .and_then(|p| p.video.as_ref())
        .is_none_or(|v| v.id != list[1].id)
    {
        pump(&mut app);
    }
    assert!(Arc::ptr_eq(
        &prepared,
        app.preview.as_ref().unwrap().stream.as_ref().unwrap()
    ));
    app.audio.change_speed(1.5).unwrap();
    app.speed = 1.5;
    while app.audio.player.as_ref().unwrap().get_pos() < Duration::from_millis(500) {
        pump(&mut app);
    }
    app.step(-1);
    while app.download.busy() {
        pump(&mut app);
    }
    assert_eq!(
        app.preview.as_ref().unwrap().video.as_ref().unwrap().id,
        list[0].id
    );
    println!("Automatic next / speed / previous OK");
}
pub(crate) fn ordered(first: &Video, list: &[Video]) -> Vec<Video> {
    use crate::lyrics::{key, song_query};

    let mut seen = std::collections::HashSet::new();
    let mut ids = std::collections::HashSet::new();
    let mut pool = Vec::new();
    let mood = crate::mood::classify(&first.title);
    // Restrict the candidate pool before spacing artists or scoring mood.
    // This also binds shuffle, prefetch and repeat-all to the same pool.
    let vpop = first.is_vpop();
    for v in std::iter::once(first)
        .chain(list)
        .filter(|v| v.source == first.source)
    {
        if !v.short_song() || (vpop && !v.is_vpop()) {
            continue;
        }
        if !ids.insert(&v.id) {
            continue;
        }
        let (name, artist) = song_query(&v.title, &v.artist);
        let song = key(name);
        let band = key(artist);
        if !song.is_empty() && !band.is_empty() && !seen.insert((song, band.clone())) {
            continue;
        }
        let mismatch = mood.is_some() && crate::mood::classify(&v.title) != mood;
        pool.push((v, band, mismatch));
    }
    let mut order = Vec::new();
    let mut recent = std::collections::VecDeque::new();
    while !pool.is_empty() {
        let i = if order.is_empty() {
            0
        } else {
            pool.iter()
                .enumerate()
                .min_by_key(|(rank, (_, artist, other))| {
                    let repeat = if artist.is_empty() {
                        0
                    } else if recent.front() == Some(artist) {
                        12
                    } else if recent.contains(artist) {
                        4
                    } else {
                        0
                    };
                    rank + repeat + usize::from(*other) * 6
                })
                .unwrap()
                .0
        };
        let (v, band, _) = pool.remove(i);
        recent.push_front(band);
        recent.truncate(2);
        order.push(v.clone());
    }
    order
}
#[test]
fn online_order_preserves_selection_and_varies_channels() {
    let video = |id: &str, title: &str, artist: &str| Video {
        id: id.into(),
        title: title.into(),
        artist: artist.into(),
        duration: "4:00".into(),
        source: Source::YouTube,
        thumbnail: None,
        cover: Default::default(),
    };
    let list = [
        video("1", "Rain", "A"),
        video("2", "Sky", "A"),
        video("3", "A - Rain (Official Video)", "A - Topic"),
        video("4", "Light", "B"),
    ];
    let q = ordered(&list[2], &list);
    assert_eq!(
        q.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(),
        ["3", "4", "2"]
    );
}
#[test]
#[ignore = "requires public streams"]
fn direct_probe() {
    use crate::youtube::progressive::StreamTrack;
    use rodio::Source as _;
    for video in [
        tiktok("https://www.tiktok.com/@scout2015/video/6718335390845095173")
            .unwrap()
            .remove(0),
        soundcloud("lofi").unwrap().remove(0),
        soundcloud("https://soundcloud.com/coldplay/yellow")
            .unwrap()
            .remove(0),
    ] {
        println!("Testing {}", video.id);
        // A saved track must resolve again without a cached stream or original search result.
        let mut db = crate::Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
        db.save_video(&video).unwrap();
        let list = db.create_with_song("Direct", &video.url()).unwrap();
        let video = db
            .videos()
            .unwrap()
            .remove(&db.members(list).unwrap()[0])
            .unwrap();
        let mut download = crate::online::Download::default();
        download.play_list(
            egui::Context::default(),
            video.clone(),
            std::slice::from_ref(&video),
        );
        let started = std::time::Instant::now();
        let preview = loop {
            if let Some(result) = download.poll() {
                let crate::online::ResultFile::Temporary(p) = result.unwrap() else {
                    panic!("unexpected saved file")
                };
                break p;
            }
            assert!(started.elapsed().as_secs() < 60);
            std::thread::sleep(Duration::from_millis(30));
        };
        assert_eq!(preview.video.as_ref().unwrap().url(), video.url());
        assert_eq!(download.queue(Some(&preview)).unwrap().0.len(), 1);
        let mut audio = crate::audio::Audio::default();
        audio.online(&preview, 0., 1.).unwrap();
        let p = audio.player.as_ref().unwrap();
        while p.get_pos() < Duration::from_millis(250) {
            assert!(started.elapsed().as_secs() < 65);
            std::thread::sleep(Duration::from_millis(20));
        }
        drop(audio);
        let track = preview.direct.unwrap();
        let duration = track.format().2;
        println!("duration={duration:?} preview={}", track.clip);
        let (mut src, clock) = progressive::Buffered::start(track);
        for at in [Duration::ZERO, duration / 2] {
            if !at.is_zero() {
                src.try_seek(at).unwrap();
            }
            let start = std::time::Instant::now();
            let mut peak = 0f32;
            let length = if at.is_zero() && duration.as_secs() > 24 {
                12
            } else {
                2
            };
            while clock.position() < at + Duration::from_secs(length) {
                for _ in 0..1024 {
                    peak = peak.max(
                        src.next()
                            .unwrap_or_else(|| {
                                panic!("stopped at {:?} {:?}", clock.position(), clock.error())
                            })
                            .abs(),
                    );
                }
                if clock.waiting() {
                    std::thread::sleep(Duration::from_millis(4));
                }
                assert!(start.elapsed().as_secs() < 35);
            }
            println!("at {:?} peak {peak}", clock.position());
            assert!(peak > 0.00001);
        }
    }
}
#[test]
#[ignore = "requires YouTube and SoundCloud"]
fn pages_probe() {
    let mut p = Pages {
        yt: Some(String::new()),
        sc: Some(0),
    };
    let mut ids = std::collections::HashSet::new();
    for i in 1..=3 {
        let (rows, next) = p.fetch("Sơn Tùng M-TP").unwrap();
        let yt = rows.iter().filter(|r| r.source == Source::YouTube).count();
        let sc = rows.len() - yt;
        for r in rows {
            ids.insert(r.url());
        }
        println!("page {i}: YT {yt}, SC {sc}, unique {}", ids.len());
        assert!(yt > 0 && sc > 0);
        p = next;
    }
    assert!(ids.len() > 100);
}
