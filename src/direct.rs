//! Public SoundCloud transcodings and the music attached to a TikTok post.
use crate::youtube::{
    Source as Platform, Video,
    progressive::{Control, StreamTrack},
};
use reqwest::{
    Url,
    blocking::{Client, Response},
};
use rodio::{Decoder, Source};
use serde_json::Value;
use std::{
    io::{self, Read, Seek, SeekFrom},
    num::NonZero,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, String>;
const STEP: u64 = 32 * 1024;
fn valid(u: &Url, hosts: &[&str]) -> bool {
    u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && u.port().is_none()
        && u.host_str().is_some_and(|h| {
            hosts
                .iter()
                .any(|s| h == *s || s.starts_with('.') && h.ends_with(s))
        })
}
fn media(u: &Url) -> bool {
    valid(
        u,
        &[
            ".sndcdn.com",
            ".soundcloud.cloud",
            ".tiktokcdn.com",
            ".tiktokcdn-us.com",
            ".tiktokcdn-eu.com",
            ".tiktokv.com",
            ".tiktok.com",
            ".byteoversea.com",
            ".muscdn.com",
        ],
    )
}
fn client() -> Result<Client> {
    Client::builder()
        .https_only(true)
        .user_agent("Mozilla/5.0")
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() < 4 && media(a.url()) {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .build()
        .map_err(|_| "Không thể mở kết nối".into())
}
fn read(r: Response, max: u64) -> Result<Vec<u8>> {
    if !r.status().is_success() {
        return Err(format!("Máy chủ trả về {}", r.status()));
    }
    let mut data = vec![];
    r.take(max + 1)
        .read_to_end(&mut data)
        .map_err(|_| "Đọc dữ liệu bị gián đoạn")?;
    if data.len() as u64 > max || data.is_empty() {
        return Err("Đoạn âm thanh không hợp lệ".into());
    }
    Ok(data)
}
fn get(c: &Client, url: &str) -> Result<Vec<u8>> {
    read(
        c.get(url)
            .send()
            .map_err(|_| "Không kết nối được máy chủ")?,
        6 * 1024 * 1024,
    )
}
fn check(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err("Đã hủy".into())
    } else {
        Ok(())
    }
}
// Public web application identifier, cached only in memory.
fn app_id(c: &Client, page: &str, cancel: &AtomicBool) -> Result<String> {
    if let Ok(id) = std::env::var("SOUNDCLOUD_CLIENT_ID")
        && !id.trim().is_empty()
    {
        return Ok(id);
    }
    static CACHE: OnceLock<Mutex<Option<(Instant, String)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some((t, id)) = &*cache.lock().unwrap()
        && t.elapsed().as_secs() < 21600
    {
        return Ok(id.clone());
    }
    let urls: Vec<_> = page
        .split('"')
        .filter(|s| s.starts_with("https://a-v2.sndcdn.com/assets/") && s.ends_with(".js"))
        .collect();
    for url in urls.into_iter().rev().take(6) {
        check(cancel)?;
        let Ok(js) = get(c, url) else { continue };
        let js = String::from_utf8_lossy(&js);
        for marker in ["client_id:\"", "client_id="] {
            if let Some(id) = js
                .split(marker)
                .skip(1)
                .filter_map(|v| v.get(..32))
                .find(|v| v.bytes().all(|b| b.is_ascii_alphanumeric()))
            {
                *cache.lock().unwrap() = Some((Instant::now(), id.to_owned()));
                return Ok(id.to_owned());
            }
        }
    }
    Err("SoundCloud chưa cung cấp thông tin phát".into())
}
fn track_info(c: &Client, v: &Video, cancel: &AtomicBool) -> Result<(Value, String)> {
    let page = get(c, &v.url())?;
    let html = String::from_utf8_lossy(&page);
    let raw = html
        .split_once("window.__sc_hydration = ")
        .and_then(|(_, p)| p.split_once(";</script>"))
        .ok_or("Không đọc được bài SoundCloud")?
        .0;
    let rows: Vec<Value> =
        serde_json::from_str(raw).map_err(|_| "Không đọc được dữ liệu SoundCloud")?;
    let t = &rows
        .iter()
        .find(|x| x["hydratable"] == "sound")
        .ok_or("Không tìm thấy bài SoundCloud")?["data"];
    if t["streamable"] != true || !matches!(t["policy"].as_str(), Some("ALLOW" | "SNIP")) {
        return Err("SoundCloud không cho phát bài này".into());
    }
    let id = app_id(c, &html, cancel)?;
    Ok((t.clone(), id))
}
fn sc(c: &Client, v: &Video, cancel: &AtomicBool) -> Result<(Vec<Url>, Duration, bool)> {
    let (t, id) = track_info(c, v, cancel)?;
    let mut formats = vec![];
    for f in t["media"]["transcodings"]
        .as_array()
        .ok_or("Không có âm thanh SoundCloud")?
    {
        let protocol = f["format"]["protocol"].as_str().unwrap_or_default();
        let mime = f["format"]["mime_type"].as_str().unwrap_or_default();
        if f["preset"] == "abr_sq"
            || !matches!(protocol, "progressive" | "hls")
            || mime.contains("opus")
        {
            continue;
        }
        let Some(mut u) = f["url"]
            .as_str()
            .and_then(|s| Url::parse(s).ok())
            .filter(|u| valid(u, &["api-v2.soundcloud.com"]))
        else {
            continue;
        };
        u.query_pairs_mut().append_pair("client_id", &id);
        formats.push((protocol != "progressive", u, f["snipped"] == true));
    }
    formats.sort_by_key(|f| f.0);
    let mut urls = vec![];
    let mut clip = t["policy"] == "SNIP";
    for (_, u, short) in formats {
        check(cancel)?;
        if let Ok(b) = get(c, u.as_str())
            && let Ok(data) = serde_json::from_slice::<Value>(&b)
            && let Some(url) = data["url"]
                .as_str()
                .and_then(|s| Url::parse(s).ok())
                .filter(media)
        {
            urls.push(url);
            clip |= short;
        }
    }
    Ok((
        urls,
        Duration::from_millis(t["duration"].as_u64().unwrap_or(0)),
        clip,
    ))
}
// Read only the music asset belonging to this public post. Never retain the signed URL.
fn post_music(html: &str, id: &str) -> Option<(Url, Duration)> {
    let (_, script) = html.split_once("id=\"__UNIVERSAL_DATA_FOR_REHYDRATION__\"")?;
    let (_, body) = script.split_once('>')?;
    let data: Value = serde_json::from_str(body.split_once("</script>")?.0).ok()?;
    let item = &data["__DEFAULT_SCOPE__"]["webapp.video-detail"]["itemInfo"]["itemStruct"];
    if item["id"].as_str()? != id
        || item["privateItem"].as_bool() == Some(true)
        || item["music"]["private"].as_bool() == Some(true)
    {
        return None;
    }
    let url = Url::parse(item["music"]["playUrl"].as_str()?).ok()?;
    let secs = item["music"]["duration"].as_u64()?;
    (media(&url) && secs > 0 && secs <= 86400).then_some((url, Duration::from_secs(secs)))
}
#[test]
fn public_music_matches_requested_post() {
    let page = r#"<script id="__UNIVERSAL_DATA_FOR_REHYDRATION__">{"__DEFAULT_SCOPE__":{"webapp.video-detail":{"itemInfo":{"itemStruct":{"id":"123","music":{"playUrl":"https://v16m.tiktokcdn.com/audio","duration":10}}}}}}</script>"#;
    assert_eq!(post_music(page, "123").unwrap().1, Duration::from_secs(10));
    assert!(post_music(page, "456").is_none());
    assert!(post_music(&page.replace("v16m.tiktokcdn.com", "example.org"), "123").is_none());
}
fn public_music(c: &Client, v: &Video) -> Option<(Url, Duration)> {
    let id = v.id.rsplit('/').next()?;
    let response = c
        .get(v.url())
        .header(
            reqwest::header::USER_AGENT,
            concat!("Meowsic/", env!("CARGO_PKG_VERSION")),
        )
        .timeout(Duration::from_secs(6))
        .send()
        .ok()?;
    let body = read(response, 3 * 1024 * 1024).ok()?;
    post_music(std::str::from_utf8(&body).ok()?, id)
}
pub(crate) fn tiktok_duration(v: &Video) -> Option<Duration> {
    public_music(&client().ok()?, v).map(|(_, duration)| duration)
}
fn tt(c: &Client, v: &Video, cancel: &AtomicBool) -> Result<(Vec<Url>, Duration, bool)> {
    let id = v.id.rsplit('/').next().ok_or("Link TikTok không hợp lệ")?;
    let request = || {
        c.request(reqwest::Method::OPTIONS,"https://api16-normal-useast5.tiktokv.us/aweme/v1/feed/")
        .query(&[("aweme_id",id),("version_name","1.1.9"),("version_code","2018111632"),("build_number","1.1.9"),("device_platform","android"),("device_type","Pixel 4"),("os_version","10"),("os_api","29"),("region","US"),("channel","googleplay")])
        .header("User-Agent","com.zhiliaoapp.musically/300904 (2018111632; U; Android 10; en_US; Pixel 4; Build/QQ3A.200805.001; Cronet/58.0.2991.0)")
        .send()
    };
    let r = match request() {
        Err(e) if e.is_timeout() || e.is_connect() => {
            check(cancel)?;
            request()
        }
        r => r,
    }
    .map_err(|_| "Không kết nối được TikTok")?;
    let data: Value = serde_json::from_slice(&read(r, 8 * 1024 * 1024)?)
        .map_err(|_| "TikTok không trả thông tin âm thanh")?;
    let music = &data["aweme_list"]
        .as_array()
        .and_then(|a| a.iter().find(|v| v["aweme_id"] == id))
        .ok_or("TikTok không cung cấp video này")?["music"];
    let urls = music["play_url"]["url_list"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| Url::parse(v.as_str()?).ok())
        .filter(media)
        .take(3)
        .collect();
    Ok((
        urls,
        Duration::from_secs(music["duration"].as_u64().unwrap_or(0)),
        false,
    ))
}

enum Parts {
    File {
        url: Url,
        size: u64,
    },
    Hls {
        init: Vec<u8>,
        list: Vec<(Duration, Url)>,
    },
}
pub struct Direct {
    client: Client,
    parts: Parts,
    first: Vec<u8>,
    hint: &'static str,
    duration: Duration,
    channels: NonZero<u16>,
    rate: NonZero<u32>,
    pub clip: bool,
}
fn parse_list(c: &Client, url: &Url, body: &str) -> Result<(Parts, Duration)> {
    let mut init = vec![];
    let mut list = vec![];
    let mut time = Duration::ZERO;
    let mut span = None;
    let resolve = |s: &str| {
        url.join(s)
            .ok()
            .filter(media)
            .ok_or("Địa chỉ đoạn nhạc không hợp lệ")
    };
    for line in body.lines().map(str::trim) {
        if line.starts_with("#EXT-X-KEY") || line.starts_with("#EXT-X-BYTERANGE") {
            return Err("Định dạng HLS chưa hỗ trợ".into());
        }
        if let Some(s) = line.strip_prefix("#EXT-X-MAP:URI=\"") {
            init = get(c, resolve(s.split('"').next().unwrap_or(""))?.as_str())?;
        } else if let Some(s) = line.strip_prefix("#EXTINF:") {
            let t = s
                .split(',')
                .next()
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|v| *v > 0. && *v <= 120.)
                .ok_or("Thời lượng HLS không hợp lệ")?;
            span = Some(Duration::from_secs_f64(t));
        } else if !line.starts_with('#')
            && !line.is_empty()
            && let Some(d) = span.take()
        {
            list.push((time, resolve(line)?));
            time += d;
        }
    }
    if list.is_empty() {
        return Err("Danh sách phát trống".into());
    }
    Ok((Parts::Hls { init, list }, time))
}
fn range(c: &Client, url: &Url, at: u64, end: u64) -> Result<(Vec<u8>, u64)> {
    let mut req = c
        .get(url.clone())
        .header("Range", format!("bytes={at}-{end}"));
    if url.host_str().is_some_and(|h| h.contains("tiktok")) {
        req = req.header("Referer", "https://www.tiktok.com/");
    }
    let r = req.send().map_err(|_| "Không lấy được đoạn nhạc")?;
    if r.status() != 206 {
        return Err(format!(
            "Máy chủ không hỗ trợ phát theo đoạn ({})",
            r.status()
        ));
    }
    let header = r
        .headers()
        .get("content-range")
        .and_then(|s| s.to_str().ok())
        .ok_or("Không có thông tin vùng tải")?;
    let size = header
        .rsplit('/')
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|n| *n > at && *n <= 4_000_000_000)
        .ok_or("Kích thước âm thanh không hợp lệ")?;
    let last = end.min(size - 1);
    if header != format!("bytes {at}-{last}/{size}") {
        return Err("Sai vùng âm thanh".into());
    }
    let bytes = read(r, STEP)?;
    if bytes.len() as u64 != last - at + 1 {
        return Err("Thiếu dữ liệu âm thanh".into());
    }
    Ok((bytes, size))
}
impl Direct {
    pub fn open(v: &Video, cancel: &AtomicBool) -> Result<Arc<Self>> {
        let c = client()?;
        if v.source == Platform::TikTok
            && let Some((url, duration)) = public_music(&c, v)
        {
            check(cancel)?;
            if let Ok(t) = Self::prepare(&c, url, duration, false, cancel) {
                return Ok(t);
            }
        }
        check(cancel)?;
        let (urls, duration, clip) = match v.source {
            Platform::SoundCloud => sc(&c, v, cancel)?,
            Platform::TikTok => tt(&c, v, cancel)?,
            _ => return Err("Sai nguồn nhạc".into()),
        };
        let mut error = "Nguồn không cung cấp âm thanh tương thích".to_string();
        for u in urls {
            check(cancel)?;
            match Self::prepare(&c, u, duration, clip, cancel) {
                Ok(t) => return Ok(t),
                Err(e) => error = e,
            }
        }
        Err(error)
    }
    fn prepare(
        c: &Client,
        url: Url,
        mut duration: Duration,
        clip: bool,
        cancel: &AtomicBool,
    ) -> Result<Arc<Self>> {
        let (parts, first, hint) = if url.path().contains(".m3u8")
            || url
                .host_str()
                .is_some_and(|s| s.ends_with(".soundcloud.cloud"))
        {
            let bytes = get(c, url.as_str())?;
            let (parts, total) = parse_list(
                c,
                &url,
                std::str::from_utf8(&bytes).map_err(|_| "Không đọc được HLS")?,
            )?;
            duration = total;
            let Parts::Hls { list, init } = &parts else {
                unreachable!()
            };
            check(cancel)?;
            let first = get(c, list[0].1.as_str())?;
            let hint = if init.is_empty() { "mp3" } else { "m4a" };
            (parts, first, hint)
        } else {
            let (first, size) = range(c, &url, 0, STEP - 1)?;
            let hint = if first.get(4..8) == Some(b"ftyp") {
                "m4a"
            } else {
                "mp3"
            };
            (Parts::File { url, size }, first, hint)
        };
        let mut track = Arc::new(Self {
            client: c.clone(),
            parts,
            first,
            hint,
            duration,
            channels: NonZero::new(2).unwrap(),
            rate: NonZero::new(44100).unwrap(),
            clip,
        });
        let mut d = track.decoder(0, Arc::new(Control::default()), 0)?;
        let channels = d.channels();
        let rate = d.sample_rate();
        if matches!(track.parts, Parts::File { .. })
            && let Some(t) = d.total_duration()
            && !t.is_zero()
        {
            duration = t;
        }
        d.next().ok_or("Không giải mã được mẫu đầu tiên")?;
        drop(d);
        if duration.is_zero() {
            return Err("Thiếu thời lượng bài".into());
        }
        let inner = Arc::get_mut(&mut track).unwrap();
        inner.duration = duration;
        inner.channels = channels;
        inner.rate = rate;
        Ok(track)
    }
    pub(crate) fn audio_file(self: &Arc<Self>) -> Result<(&'static str, impl Read + use<>)> {
        if self.clip {
            return Err("SoundCloud chỉ cung cấp bản nghe thử cho bài này.".into());
        }
        Ok((
            self.hint,
            Reader {
                track: self.clone(),
                index: 0,
                control: Arc::new(Control::default()),
                epoch: 0,
                pos: 0,
                chunk: vec![],
                offset: 0,
            },
        ))
    }
    fn decoder(
        self: &Arc<Self>,
        index: usize,
        control: Arc<Control>,
        epoch: u64,
    ) -> Result<Decoder<Reader>> {
        let reader = Reader {
            track: self.clone(),
            index,
            control,
            epoch,
            pos: 0,
            chunk: vec![],
            offset: 0,
        };
        let builder = Decoder::builder().with_hint(self.hint).with_data(reader);
        let builder = match self.parts {
            Parts::File { size, .. } => builder.with_byte_len(size).with_seekable(true),
            _ => builder.with_seekable(false),
        };
        builder
            .build()
            .map_err(|e| format!("Không mở được âm thanh {}: {e}", self.hint))
    }
}
struct Reader {
    track: Arc<Direct>,
    index: usize,
    control: Arc<Control>,
    epoch: u64,
    pos: u64,
    chunk: Vec<u8>,
    offset: u64,
}
impl Seek for Reader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let Parts::File { size, .. } = self.track.parts else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        let p = match from {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
            SeekFrom::End(d) => size.checked_add_signed(d),
        };
        self.pos = p.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}
impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.control.stale(self.epoch) {
            return Ok(0);
        }
        let t = &self.track;
        let fail = |e: String| {
            self.control.fail(self.epoch, e.clone());
            io::Error::other(e)
        };
        let data = match &t.parts {
            Parts::File { size, url } => {
                if self.pos >= *size {
                    return Ok(0);
                }
                if self.pos < t.first.len() as u64 {
                    &t.first[self.pos as usize..]
                } else {
                    if self.pos < self.offset || self.pos >= self.offset + self.chunk.len() as u64 {
                        let at = self.pos / STEP * STEP;
                        let fetch = || range(&t.client, url, at, (at + STEP).min(*size) - 1);
                        let (chunk, n) = fetch().or_else(|_| fetch()).map_err(fail)?;
                        if n != *size {
                            return Err(fail("Nguồn nhạc đã thay đổi".into()));
                        }
                        self.chunk = chunk;
                        self.offset = at;
                    }
                    &self.chunk[(self.pos - self.offset) as usize..]
                }
            }
            Parts::Hls { init, list } => {
                if self.pos < init.len() as u64 {
                    &init[self.pos as usize..]
                } else {
                    if self.pos >= self.offset + self.chunk.len() as u64 {
                        let Some((_, url)) = list.get(self.index) else {
                            return Ok(0);
                        };
                        self.chunk = if self.index == 0 {
                            t.first.clone()
                        } else {
                            get(&t.client, url.as_str())
                                .or_else(|_| get(&t.client, url.as_str()))
                                .map_err(fail)?
                        };
                        self.offset = self.pos;
                        self.index += 1;
                    }
                    &self.chunk[(self.pos - self.offset) as usize..]
                }
            }
        };
        let n = buf.len().min(data.len());
        buf[..n].copy_from_slice(&data[..n]);
        self.pos += n as u64;
        Ok(n)
    }
}
impl StreamTrack for Direct {
    fn format(&self) -> (NonZero<u16>, NonZero<u32>, Duration) {
        (self.channels, self.rate, self.duration)
    }
    fn decode(
        self: &Arc<Self>,
        target: Duration,
        control: Arc<Control>,
        epoch: u64,
    ) -> Result<(Box<dyn Iterator<Item = f32>>, Duration)> {
        let (index, base) = match &self.parts {
            Parts::Hls { list, .. } => {
                let i = list
                    .partition_point(|(t, _)| *t <= target)
                    .saturating_sub(1);
                (i, list[i].0)
            }
            _ => (0, target),
        };
        let mut d = self.decoder(index, control, epoch)?;
        if matches!(self.parts, Parts::File { .. }) && !target.is_zero() {
            d.try_seek(target).map_err(|_| "Không tua được đoạn nhạc")?;
        }
        Ok((Box::new(d), base))
    }
}
mod stations;
pub(crate) use stations::station;
pub(crate) fn search_soundcloud(q: &str, offset: usize) -> Result<Vec<Value>> {
    let c = client()?;
    let cancel = AtomicBool::new(false);
    let id = app_id(&c, "", &cancel).or_else(|_| {
        let page = get(&c, "https://soundcloud.com/")?;
        app_id(&c, &String::from_utf8_lossy(&page), &cancel)
    })?;
    let response = c
        .get("https://api-v2.soundcloud.com/search/tracks")
        .query(&[
            ("q", q),
            ("limit", "40"),
            ("offset", &offset.to_string()),
            ("client_id", &id),
        ])
        .send()
        .map_err(|_| "Không thể tìm kiếm trên SoundCloud")?;
    let mut json: Value = serde_json::from_slice(&read(response, 6 * 1024 * 1024)?)
        .map_err(|_| "SoundCloud trả dữ liệu không hợp lệ")?;
    json["collection"]
        .as_array_mut()
        .map(std::mem::take)
        .ok_or("Không đọc được kết quả SoundCloud".into())
}
