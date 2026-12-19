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

// Same public player profile first, with fallback profiles if YouTube rejects a URL (403/410) mid-stream.
struct Profile {
    name: &'static str,
    version: &'static str,
    client_id: &'static str,
    agent: &'static str,
    device_make: Option<&'static str>,
    device_model: Option<&'static str>,
    os_name: &'static str,
    os_version: &'static str,
    android_sdk: Option<u32>,
}

const PROFILES: &[Profile] = &[
    Profile {
        name: "VISIONOS",
        version: "1.04",
        client_id: "101",
        agent: "com.google.ios.youtube/1.04 (RealityDevice17,1; U; CPU OS 26_6_0 like Mac OS X; en_US)",
        device_make: Some("Apple"),
        device_model: Some("RealityDevice17,1"),
        os_name: "visionOS",
        os_version: "26.6.0.23O770",
        android_sdk: None,
    },
    Profile {
        name: "ANDROID_VR",
        version: "1.60.19",
        client_id: "28",
        agent: "com.google.android.apps.youtube.vr.oculus/1.60.19 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
        device_make: Some("Oculus"),
        device_model: Some("Quest 3"),
        os_name: "Android",
        os_version: "12L",
        android_sdk: Some(32),
    },
    Profile {
        name: "IOS",
        version: "20.10.4",
        client_id: "5",
        agent: "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
        device_make: Some("Apple"),
        device_model: Some("iPhone16,2"),
        os_name: "iPhone",
        os_version: "18.3.2.22D82",
        android_sdk: None,
    },
    Profile {
        name: "ANDROID",
        version: "20.10.38",
        client_id: "3",
        agent: "com.google.android.youtube/20.10.38 (Linux; U; Android 14) gzip",
        device_make: None,
        device_model: None,
        os_name: "Android",
        os_version: "14",
        android_sdk: Some(34),
    },
];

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
    profile: usize,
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
        let max_retries = (PROFILES.len() + 1) as u8;
        loop {
            let err = match self.read_block(buf) {
                Ok(n) => return Ok(n),
                Err(e) => e,
            };
            self.response = None;
            if self.cancel.load(Ordering::Relaxed)
                || self.refreshes >= max_retries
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
                // Brief backoff so we don't hammer googlevideo.com immediately on 403/410.
                let delay = (250 * u64::from(self.refreshes)).min(1000);
                if !pause_cancelable(delay, self.cancel) {
                    return Err(Error::other("Đã hủy tải"));
                }
            }
            // Refresh a short-lived/rejected media URL, rotating player profiles on 403/410.
            // A partial file must stay on the same rendition (matching size, itag, and lmt).
            if denied || self.refreshes >= 2 {
                let start = if denied {
                    (self.profile + 1) % PROFILES.len()
                } else {
                    self.profile
                };
                let same_as = (self.at > 0).then_some((&self.url, self.size));
                match resolve_fallback(self.kind, &self.id, self.cancel, start, same_as) {
                    Ok((client, url, size, chosen)) => {
                        if self.at == 0 && size != self.size {
                            return Err(Error::other("Nguồn phát đã thay đổi. Hãy chọn lại bài."));
                        }
                        self.client = client;
                        self.url = url;
                        self.profile = chosen;
                    }
                    Err(msg) => {
                        // Preserve original 403/410 error if fallback profiles also fail.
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
            let response = self
                .client
                .get(self.url.clone())
                .timeout(Duration::from_secs(if end - self.at < 192 * 1024 {
                    10
                } else {
                    30
                }))
                .header("Range", format!("bytes={}-{end}", self.at))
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
            let partial = response.status() == 206
                && response
                    .headers()
                    .get("content-range")
                    .is_some_and(|r| r == range.as_str())
                && response.content_length() == Some(end + 1 - self.at);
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
    let (client, url, size, profile) = resolve_fallback(kind, id, cancel, 0, None)?;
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
            profile,
            refreshes: 0,
        },
        size,
    ))
}
fn resolve_fallback(
    kind: Stream,
    id: &str,
    cancel: &AtomicBool,
    start: usize,
    same_as: Option<(&Url, u64)>,
) -> Result<(Client, Url, u64, usize), String> {
    let mut last_err = None;
    for offset in 0..PROFILES.len() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Đã hủy".into());
        }
        let idx = (start + offset) % PROFILES.len();
        match resolve_with(kind, id, cancel, idx) {
            Ok((client, url, size)) => {
                if let Some((prev_url, prev_size)) = same_as
                    && (size != prev_size || !same_media(prev_url, &url))
                {
                    last_err = Some("Nguồn phát đã thay đổi. Hãy chọn lại bài.".to_owned());
                    continue;
                }
                return Ok((client, url, size, idx));
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| "Không lấy được thông tin phát từ YouTube".into()))
}
fn resolve_with(
    kind: Stream,
    id: &str,
    cancel: &AtomicBool,
    profile_idx: usize,
) -> Result<(Client, Url, u64), String> {
    let profile = &PROFILES[profile_idx];
    let client = Client::builder()
        .user_agent(profile.agent)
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
            .header("X-YouTube-Client-Name", profile.client_id)
            .header("X-YouTube-Client-Version", profile.version);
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
    let mut client_json = json!({
        "clientName": profile.name,
        "clientVersion": profile.version,
        "hl": "vi",
        "gl": "VN",
        "osName": profile.os_name,
        "osVersion": profile.os_version,
    });
    if let Some(make) = profile.device_make {
        client_json["deviceMake"] = json!(make);
    }
    if let Some(model) = profile.device_model {
        client_json["deviceModel"] = json!(model);
    }
    if let Some(sdk) = profile.android_sdk {
        client_json["androidSdkVersion"] = json!(sdk);
    }
    let mut body = json!({"context":{"client":client_json}});
    if let Ok(data) = post("visitor_id", body.clone())
        && let Some(visitor) = data["responseContext"]["visitorData"].as_str()
    {
        body["context"]["client"]["visitorData"] = json!(visitor);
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
        profile: 0,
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
    profile: usize,
}
impl Remote {
    pub fn open(kind: Stream, id: &str, cancel: &AtomicBool) -> Result<Self, String> {
        let (client, url, size, profile) = resolve_fallback(kind, id, cancel, 0, None)?;
        Ok(Self {
            client,
            url,
            size,
            kind,
            id: id.to_owned(),
            profile,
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
            profile: self.profile,
            refreshes: 0,
        };
        let mut bytes = vec![0; (end - start) as usize];
        let result = reader.read_exact(&mut bytes);
        // Always persist any refreshed URL/client/profile so the next retry doesn't reuse a rejected URL.
        self.client = reader.client;
        self.url = reader.url;
        self.profile = reader.profile;
        result?;
        Ok(bytes)
    }
}
