use super::{Value, json};
use reqwest::{
    Url,
    blocking::{Client, Response},
};
use std::{
    io::Read,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

// Same public player profile as the PC app. Only accept a directly supplied AAC stream.
const AGENT: &str =
    "com.google.ios.youtube/1.04 (RealityDevice17,1; U; CPU OS 26_6_0 like Mac OS X; en_US)";

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Stream {
    Audio,
    SmallAudio,
    Video,
    SmallVideo,
}
fn select_media(data: &Value, id: &str, kind: Stream) -> Result<(Url, u64), String> {
    if data["playabilityStatus"]["status"] != "OK" {
        let reason = data["playabilityStatus"]["reason"]
            .as_str()
            .unwrap_or("Bài này hiện không phát được");
        return Err(format!("YouTube · {reason}"));
    }
    if data["videoDetails"]["videoId"] != id {
        return Err("YouTube trả về sai bài hát".into());
    }
    data["streamingData"]["adaptiveFormats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let mime = item["mimeType"].as_str()?;
            let kbps = item["bitrate"].as_u64().unwrap_or_default() / 1000;
            let score = match kind {
                Stream::Video | Stream::SmallVideo => {
                    let height = item["height"].as_u64()?;
                    if !mime.starts_with("video/mp4;")
                        || !mime.contains("avc1")
                        || height > if kind == Stream::SmallVideo { 360 } else { 720 }
                    {
                        return None;
                    }
                    height
                }
                _ => {
                    if !mime.starts_with("audio/mp4;") || !mime.contains("mp4a.40.2") {
                        return None;
                    }
                    if kind == Stream::Audio {
                        kbps
                    } else {
                        u64::MAX - kbps
                    }
                }
            };
            let url = Url::parse(item["url"].as_str()?).ok()?;
            if !media_url(&url) {
                return None;
            }
            let size = item["contentLength"].as_str()?.parse::<u64>().ok()?;
            (size > 0).then_some((url, size, score))
        })
        .max_by_key(|f| f.2)
        .map(|(url, size, _)| (url, size))
        .ok_or_else(|| "YouTube không cung cấp định dạng phù hợp cho bài này".into())
}
fn media_url(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url
            .host_str()
            .is_some_and(|h| h.ends_with(".googlevideo.com"))
}
struct AudioReader<'a> {
    client: Client,
    url: Url,
    size: u64,
    at: u64,
    limit: u64,
    response: Option<Response>,
    end: u64,
    cancel: &'a AtomicBool,
    id: String,
    kind: Stream,
    query_range: bool,
    refreshes: u8,
}

fn pause_cancelable(ms: u64, cancel: &AtomicBool) -> bool {
    let steps = ms / 50;
    for _ in 0..steps {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let rem = ms % 50;
    if rem > 0 && !cancel.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(rem));
    }
    !cancel.load(Ordering::Relaxed)
}

impl Read for AudioReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        use std::io::{Error, ErrorKind};
        loop {
            let err = match self.read_block(buf) {
                Ok(n) => return Ok(n),
                Err(e) => e,
            };
            self.response = None;
            if self.cancel.load(Ordering::Relaxed)
                || self.refreshes >= 4
                || !matches!(
                    err.kind(),
                    ErrorKind::TimedOut | ErrorKind::UnexpectedEof | ErrorKind::PermissionDenied
                )
            {
                return Err(err);
            }
            self.refreshes += 1;
            let denied = err.kind() == ErrorKind::PermissionDenied;
            if denied {
                // Brief cancelable backoff so transient CDN 403/410 can clear.
                let delay = match self.refreshes {
                    1 => 300,
                    2 => 600,
                    3 => 1000,
                    _ => 1500,
                };
                if !pause_cancelable(delay, self.cancel) {
                    return Err(Error::other("Đã hủy tải"));
                }
                // Try the alternative range transport (?range=s-e vs Range header).
                self.query_range = !self.query_range;
            }
            // Refresh with a brand-new VISIONOS client + visitor_id + signed URL.
            // A partial file must stay on the same rendition (matching size, itag, and lmt).
            if denied || self.refreshes >= 2 {
                match resolve(self.kind, &self.id, self.cancel) {
                    Ok((client, url, size)) => {
                        if size != self.size || (self.at > 0 && !same_media(&self.url, &url)) {
                            return Err(Error::other("Nguồn phát đã thay đổi. Hãy chọn lại bài."));
                        }
                        self.client = client;
                        self.url = url;
                    }
                    Err(msg) => {
                        return Err(if denied { err } else { Error::other(msg) });
                    }
                }
            }
        }
    }
}
fn same_media(first: &Url, next: &Url) -> bool {
    ["itag", "lmt"].into_iter().all(|key| {
        let value = |url: &Url| {
            url.query_pairs()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.into_owned())
        };
        value(first).is_some_and(|v| Some(v) == value(next))
    })
}
impl AudioReader<'_> {
    fn read_block(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        use std::io::Error;
        if buf.is_empty() || self.at == self.limit {
            return Ok(0);
        }
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Error::other("Đã hủy tải"));
        }
        if self.response.is_none() {
            let end = (self.at + 4 * 1024 * 1024).min(self.limit) - 1;
            let want = end + 1 - self.at;
            let timeout = Duration::from_secs(if end - self.at < 192 * 1024 {
                10
            } else {
                30
            });
            let mut req_url = self.url.clone();
            let request = if self.query_range {
                req_url
                    .query_pairs_mut()
                    .append_pair("range", &format!("{}-{end}", self.at));
                self.client.get(req_url).timeout(timeout)
            } else {
                self.client
                    .get(req_url)
                    .timeout(timeout)
                    .header("Range", format!("bytes={}-{end}", self.at))
            };
            let response = request
                .send()
                .map_err(|_| {
                    Error::new(
                        std::io::ErrorKind::TimedOut,
                        "Không kết nối được máy chủ phát YouTube.",
                    )
                })?;
            let status = response.status();
            if matches!(status.as_u16(), 403 | 410) {
                return Err(Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!(
                        "YouTube từ chối liên kết phát ({}). Thử lại sau hoặc chọn bản khác.",
                        status.as_u16()
                    ),
                ));
            }
            if status.is_server_error() || status.as_u16() == 408 {
                return Err(Error::new(
                    std::io::ErrorKind::TimedOut,
                    format!("Máy chủ YouTube tạm thời lỗi ({status})."),
                ));
            }
            let range = format!("bytes {}-{end}/{}", self.at, self.size);
            let partial = if self.query_range {
                response.status() == 200 && response.content_length() == Some(want)
            } else {
                response.status() == 206
                    && response
                        .headers()
                        .get("content-range")
                        .is_some_and(|r| r == range.as_str())
                    && response.content_length() == Some(want)
            };
            let full = self.at == 0
                && self.limit == self.size
                && response.status() == 200
                && response.content_length() == Some(self.size);
            if !partial && !full {
                return Err(Error::other(format!(
                    "Dữ liệu YouTube không hợp lệ ({})",
                    response.status()
                )));
            }
            self.end = if full { self.size } else { end + 1 };
            self.response = Some(response);
        }
        let response = self.response.as_mut().unwrap();
        let n = response.read(buf).map_err(|_| {
            Error::new(
                std::io::ErrorKind::TimedOut,
                "Mất kết nối khi tải từ YouTube.",
            )
        })?;
        if n == 0 {
            return Err(Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "Tải nhạc bị gián đoạn",
            ));
        }
        self.at += n as u64;
        if self.at == self.end {
            self.response = None;
        }
        Ok(n)
    }
}
pub(crate) fn stream<'a>(
    kind: Stream,
    id: &str,
    cancel: &'a AtomicBool,
    limit: u64,
) -> Result<(impl Read + 'a, u64), String> {
    let (client, url, size) = resolve(kind, id, cancel)?;
    if size > limit {
        return Err(format!("Tệp vượt giới hạn {} MB", limit / 1048576));
    }
    Ok((
        AudioReader {
            client,
            url,
            size,
            at: 0,
            limit: size,
            end: 0,
            response: None,
            cancel,
            id: id.into(),
            kind,
            query_range: false,
            refreshes: 0,
        },
        size,
    ))
}
fn resolve(kind: Stream, id: &str, cancel: &AtomicBool) -> Result<(Client, Url, u64), String> {
    let client = Client::builder()
        .user_agent(AGENT)
        .https_only(true)
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() < 4 && media_url(a.url()) {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .build()
        .map_err(|_| "Không thể kết nối YouTube")?;
    let post = |endpoint: &str, body: Value| -> Result<Value, String> {
        if cancel.load(Ordering::Relaxed) {
            return Err("Đã hủy".into());
        }
        let mut request = client
            .post(format!(
                "https://www.youtube.com/youtubei/v1/{endpoint}?prettyPrint=false"
            ))
            .timeout(Duration::from_secs(12))
            .header("Content-Type", "application/json")
            .header("X-YouTube-Client-Name", "101")
            .header("X-YouTube-Client-Version", "1.04");
        if let Some(visitor) = body["context"]["client"]["visitorData"].as_str() {
            request = request.header("X-Goog-Visitor-Id", visitor);
        }
        let response = request
            .body(body.to_string())
            .send()
            .and_then(Response::error_for_status)
            .map_err(|_| "Không lấy được thông tin phát từ YouTube")?;
        serde_json::from_reader(response.take(4 * 1024 * 1024))
            .map_err(|_| "Phản hồi YouTube không hợp lệ".into())
    };
    let mut body = json!({"context":{"client":{"clientName":"VISIONOS","clientVersion":"1.04","hl":"vi","gl":"VN",
        "deviceMake":"Apple","deviceModel":"RealityDevice17,1","osName":"visionOS","osVersion":"26.6.0.23O770"}}});
    // VISIONOS requires visitorData to avoid LOGIN_REQUIRED on music tracks; retry once if needed.
    for attempt in 0..2 {
        if let Ok(data) = post("visitor_id", body.clone())
            && let Some(visitor) = data["responseContext"]["visitorData"].as_str()
        {
            body["context"]["client"]["visitorData"] = json!(visitor);
            break;
        }
        if attempt == 0 && !pause_cancelable(200, cancel) {
            return Err("Đã hủy".into());
        }
    }
    body["videoId"] = json!(id);
    let (url, size) = select_media(&post("player", body)?, id, kind)?;
    Ok((client, url, size))
}

#[test]
fn resume_only_on_same_rendition() {
    let a = Url::parse("https://a.googlevideo.com/?itag=140&lmt=9").unwrap();
    let b = Url::parse("https://b.googlevideo.com/?lmt=9&itag=140").unwrap();
    assert!(same_media(&a, &b));
    assert!(!same_media(
        &a,
        &Url::parse("https://b.googlevideo.com/?lmt=8&itag=140").unwrap()
    ));
}
#[test]
fn interrupted_range_resumes_at_consumed_byte() {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut remote = Remote {
        client: Client::builder().no_proxy().build().unwrap(),
        url: Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap(),
        size: 10,
        kind: Stream::Audio,
        id: "fixture".into(),
        query_range: false,
    };
    let server = std::thread::spawn(move || {
        for (at, body) in [(2, "234"), (5, "567")] {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let headers = BufReader::new(&socket)
                .lines()
                .map(Result::unwrap)
                .take_while(|line| !line.is_empty())
                .collect::<Vec<_>>();
            assert!(
                headers
                    .iter()
                    .any(|h| h.eq_ignore_ascii_case(&format!("range: bytes={at}-7")))
            );
            write!(socket,"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {at}-7/10\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",8-at).unwrap();
            if at == 2 {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
    assert_eq!(
        remote.range(2, 8, &AtomicBool::new(false)).unwrap(),
        b"234567"
    );
    server.join().unwrap();
}
#[test]
fn chooses_matching_public_aac_only() {
    let mut data = json!({"playabilityStatus":{"status":"OK"},"videoDetails":{"videoId":"a"},
    "streamingData":{"adaptiveFormats":[
        {"mimeType":"audio/mp4; codecs=\"mp4a.40.2\"","url":"https://cdn.googlevideo.com/audio","contentLength":"123","bitrate":120},
        {"mimeType":"audio/mp4; codecs=\"mp4a.40.2\"","url":"https://cdn.googlevideo.com.example.org/audio","contentLength":"456","bitrate":320},
        {"mimeType":"video/mp4; codecs=\"mp4a.40.2\"","url":"https://cdn.googlevideo.com/video","contentLength":"567","bitrate":480}
    ]}});
    assert_eq!(select_media(&data, "a", Stream::Audio).unwrap().1, 123);
    assert!(select_media(&data, "b", Stream::Audio).is_err());
    data["playabilityStatus"]["status"] = json!("LOGIN_REQUIRED");
    assert!(select_media(&data, "a", Stream::Audio).is_err());
}

#[derive(Clone)]
pub(super) struct Remote {
    client: Client,
    url: Url,
    pub size: u64,
    kind: Stream,
    id: String,
    query_range: bool,
}
impl Remote {
    pub fn open(kind: Stream, id: &str, cancel: &AtomicBool) -> Result<Self, String> {
        let (client, url, size) = resolve(kind, id, cancel)?;
        Ok(Self {
            client,
            url,
            size,
            kind,
            id: id.to_owned(),
            query_range: false,
        })
    }
    pub fn range(&mut self, start: u64, end: u64, cancel: &AtomicBool) -> std::io::Result<Vec<u8>> {
        if start >= end || end > self.size || end - start > 1024 * 1024 {
            return Err(std::io::Error::other("Vùng tải không hợp lệ"));
        }
        let mut reader = AudioReader {
            client: self.client.clone(),
            url: self.url.clone(),
            size: self.size,
            at: start,
            limit: end,
            response: None,
            end: 0,
            cancel,
            id: self.id.clone(),
            kind: self.kind,
            query_range: self.query_range,
            refreshes: 0,
        };
        let mut bytes = vec![0; (end - start) as usize];
        let result = reader.read_exact(&mut bytes);
        // Always persist any refreshed URL/client/transport so the next retry doesn't reuse a rejected URL.
        self.client = reader.client;
        self.url = reader.url;
        self.query_range = reader.query_range;
        result?;
        Ok(bytes)
    }
}
