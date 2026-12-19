//! Network retrieval only. Each turn runs on a worker and yields a bounded page.
use super::*;
use reqwest::blocking::Client;
use std::sync::atomic::{AtomicBool, Ordering};
mod similar;

fn client() -> Option<Client> {
    Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(9))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Meowsic/0.1.0 (Windows desktop music player)")
        .build()
        .ok()
}
fn json_response(r: reqwest::blocking::RequestBuilder) -> Option<Value> {
    read_json(r.send().ok()?)
}
fn read_json(r: reqwest::blocking::Response) -> Option<Value> {
    let mut bytes = Vec::new();
    r.error_for_status()
        .ok()?
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn parse(v: &Value, rows: &mut Vec<Video>, cursor: &mut Option<String>) {
    match v {
        Value::Object(obj) => {
            if let Some(t) = v
                .pointer("/nextRadioContinuationData/continuation")
                .and_then(Value::as_str)
                && !t.is_empty()
                && t.len() <= 16384
            {
                *cursor = Some(t.to_owned());
            }
            if let Some(r) = obj.get("playlistPanelVideoRenderer") {
                let Some(id) = r["videoId"].as_str() else {
                    return;
                };
                let name = display_text(&text(&r["title"]));
                let artist = display_text(&text(&r["shortBylineText"]));
                if rows.len() < 60
                    && id.len() == 11
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                    && !name.is_empty()
                    && !artist.is_empty()
                    && r["isPlayable"] != false
                    && !rows.iter().any(|x| x.id == id)
                {
                    rows.push(Video {
                        id: id.into(),
                        artist,
                        title: name,
                        duration: text(&r["lengthText"]),
                        source: Source::YouTube,
                        cover: Default::default(),
                        thumbnail: None,
                    });
                }
                return;
            }
            for item in obj.values() {
                parse(item, rows, cursor)
            }
        }
        Value::Array(a) => {
            for item in a {
                parse(item, rows, cursor)
            }
        }
        _ => {}
    }
}

pub(super) fn youtube(id: &str, token: Option<&str>) -> (Vec<Video>, Option<String>) {
    let context = json!({"client":{"clientName":"WEB_REMIX","clientVersion":"1.20240701.00.00","hl":"vi","gl":"VN"}});
    let body = if let Some(t) = token {
        json!({"context":context,"continuation":t})
    } else {
        json!({"context":context,"videoId":id,"playlistId":format!("RDAMVM{id}"),"tunerSettingValue":"AUTOMIX_SETTING_NORMAL","enablePersistentPlaylistPanel":true,"isAudioOnly":true})
    };
    let mut out = Vec::new();
    let mut next = None;
    if let Some(v) = client().and_then(|c| {
        json_response(
            c.post("https://www.youtube.com/youtubei/v1/next?prettyPrint=false")
                .header("Content-Type", "application/json")
                .body(body.to_string()),
        )
    }) {
        parse(&v, &mut out, &mut next);
    }
    (out, next.filter(|s| Some(s.as_str()) != token))
}

#[derive(Clone, Default)]
pub enum Cursor {
    #[default]
    First,
    YouTube(String),
    SoundCloud(usize),
    End,
}

#[derive(Default)]
pub struct Page {
    pub native: Vec<Video>,
    pub explore: Vec<Video>,
    pub next: Cursor,
}
fn lookup(seed: &Video, q: &str) -> Vec<Video> {
    match seed.source {
        Source::YouTube => search(q).unwrap_or_default(),
        Source::SoundCloud => sc_page(q, 0).map(|r| r.0).unwrap_or_default(),
        Source::TikTok => vec![],
    }
}

pub fn fetch(seed: &Video, cursor: Cursor, cancel: &AtomicBool) -> Page {
    let first = matches!(cursor, Cursor::First);
    let mut page = Page {
        next: Cursor::End,
        ..Default::default()
    };
    if cancel.load(Ordering::Relaxed) {
        return page;
    }
    match (seed.source, cursor) {
        (Source::YouTube, c) => {
            let token = if let Cursor::YouTube(ref t) = c {
                Some(t.as_str())
            } else {
                None
            };
            let (rows, next) = youtube(&seed.id, token);
            page.native = rows;
            if let Some(t) = next {
                page.next = Cursor::YouTube(t)
            }
        }
        (Source::SoundCloud, c) => {
            let offset = if let Cursor::SoundCloud(n) = c { n } else { 0 };
            if let Ok((station, related, next)) = crate::direct::station(seed, offset, cancel) {
                page.native = sc_tracks(&station);
                let mut related = sc_tracks(&related);
                if page.native.is_empty() {
                    page.native = related
                } else {
                    page.native.append(&mut related)
                }
                if let Some(offset) = next {
                    page.next = Cursor::SoundCloud(offset)
                }
            }
        }
        (Source::TikTok, _) => {
            let title = seed.title.split('#').next().unwrap_or_default().trim();
            let query = if title.is_empty() {
                &seed.artist
            } else {
                title
            };
            page.native = search(&format!(
                "{} music",
                query.chars().take(100).collect::<String>()
            ))
            .unwrap_or_default();
        }
    }
    let (_, artist) = crate::lyrics::song_query(&seed.title, &seed.artist);
    if first && page.native.is_empty() && !artist.is_empty() && !cancel.load(Ordering::Relaxed) {
        let style = if seed.is_vpop() {
            "V-Pop Việt"
        } else {
            "music"
        };
        page.native = lookup(seed, &format!("{artist} {style}"));
    }
    page
}

pub fn explore(seed: &Video, discovery: u8, query: Option<&str>, cancel: &AtomicBool) -> Page {
    let mut page = Page::default();
    if let Some(q) = query
        && !cancel.load(Ordering::Relaxed)
    {
        page.explore
            .extend(lookup(seed, q).into_iter().filter(eligible).take(12));
    }
    let (_, artist) = crate::lyrics::song_query(&seed.title, &seed.artist);
    if discovery >= 60 && !cancel.load(Ordering::Relaxed) {
        for name in similar::artists(artist)
            .into_iter()
            .take(if discovery >= 85 { 3 } else { 2 })
        {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let normalized = crate::lyrics::key(&name);
            let q = if seed.is_vpop() {
                format!("{name} nhạc Việt")
            } else {
                name
            };
            page.explore.extend(
                lookup(seed, &q)
                    .into_iter()
                    .filter(|v| {
                        crate::lyrics::key(&v.artist).contains(&normalized)
                            || crate::lyrics::key(&v.title).contains(&normalized)
                    })
                    .take(5),
            );
        }
    }
    page
}

#[test]
fn parse_panel_and_token() {
    let row = json!({"playlistPanelVideoRenderer":{"videoId":"FN7ALfpGxiI","title":{"runs":[{"text":"Nơi này có anh"}]},"shortBylineText":{"runs":[{"text":"Sơn Tùng M-TP"}]},"lengthText":{"simpleText":"4:20"}}});
    let data = json!([row,row,{"nextRadioContinuationData":{"continuation":"next"}}]);
    let (mut rows, mut token) = (vec![], None);
    parse(&data, &mut rows, &mut token);
    assert_eq!(token.as_deref(), Some("next"));
    assert_eq!(rows.len(), 1);
    assert!(rows[0].is_vpop() && rows[0].short_song());
}

#[test]
#[ignore = "live music radio, stations and artist similarity"]
fn radio_probe() {
    let (rows, token) = youtube("FN7ALfpGxiI", None);
    println!(
        "YT page={} Vietnamese={} artists={:?}",
        rows.len(),
        rows.iter().filter(|v| v.is_vpop()).count(),
        rows.iter().take(8).map(|v| &v.artist).collect::<Vec<_>>()
    );
    assert!(rows.len() >= 40 && rows.iter().all(|v| !v.artist.contains('•')));
    let (next, _) = youtube("FN7ALfpGxiI", Some(&token.unwrap()));
    let unique = next
        .iter()
        .filter(|v| !rows.iter().any(|r| r.id == v.id))
        .count();
    println!("YT continuation={} new={unique}", next.len());
    assert!(unique > 0);
    let seed = soundcloud("lofi").unwrap().remove(0);
    let (station, related, token) =
        crate::direct::station(&seed, 0, &AtomicBool::new(false)).unwrap();
    println!(
        "SC station={} related={} next={token:?}",
        sc_tracks(&station).len(),
        sc_tracks(&related).len()
    );
    assert!(!station.is_empty() && related.len() > 20);
}

#[test]
#[ignore = "MusicBrainz artist identification and ListenBrainz similarity"]
fn similar_artist_probe() {
    let artists = similar::artists("Rick Astley");
    println!("ListenBrainz {artists:?}");
    assert!(!artists.is_empty());
    assert_eq!(similar::artists("Rick Astley"), artists);
}
