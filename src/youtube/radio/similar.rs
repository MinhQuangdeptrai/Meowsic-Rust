use super::*;
use crate::lyrics::key;
use std::{sync::Mutex, time::Instant};

#[derive(Default)]
struct Cache {
    entries: std::collections::VecDeque<(String, Instant, Vec<String>)>,
}
pub(super) fn artists(name: &str) -> Vec<String> {
    let name = name.trim().trim_start_matches('@');
    let normalized = key(name);
    if normalized.len() < 2 || name.len() > 96 {
        return vec![];
    }
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    {
        let guard = cache.lock().unwrap();
        if let Some((_, _, values)) = guard.entries.iter().find(|(k, t, rows)| {
            k == &normalized && t.elapsed().as_secs() < if rows.is_empty() { 600 } else { 86400 }
        }) {
            return values.clone();
        }
    }
    let Some(values) = lookup_artists(name, &normalized) else {
        return vec![];
    };
    let mut guard = cache.lock().unwrap();
    guard
        .entries
        .push_front((normalized, Instant::now(), values.clone()));
    guard.entries.truncate(64);
    values
}

fn query(request: reqwest::blocking::RequestBuilder, musicbrainz: bool) -> Option<Value> {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    for attempt in 0..2 {
        if musicbrainz {
            let mut last = LAST.lock().ok()?;
            if last.is_some_and(|t| t.elapsed() < Duration::from_millis(1100)) {
                return None;
            }
            *last = Some(Instant::now());
        }
        let mut delay = 4;
        match request
            .try_clone()?
            .header("Accept", "application/json")
            .send()
        {
            Ok(r) if r.status().is_success() => return read_json(r),
            Ok(r) => {
                #[cfg(test)]
                println!("Artist lookup {:?} {}", r.url().host_str(), r.status());
                if !matches!(r.status().as_u16(), 429 | 502 | 503 | 504) {
                    return None;
                }
                if let Some(header) = r.headers().get("Retry-After") {
                    delay = header.to_str().ok()?.parse::<u64>().ok()?.max(2);
                    if delay > 6 {
                        return None;
                    }
                }
            }
            Err(_) => {}
        }
        if attempt == 0 {
            std::thread::sleep(Duration::from_secs(delay));
        }
    }
    None
}

fn lookup_artists(name: &str, normalized: &str) -> Option<Vec<String>> {
    let c = client()?;
    let q = format!("artist:\"{}\"", name.replace(['"', '\\'], " "));
    let response = query(
        c.get("https://musicbrainz.org/ws/2/artist/").query(&[
            ("query", q.as_str()),
            ("limit", "5"),
            ("fmt", "json"),
        ]),
        true,
    )?;
    let id = response["artists"]
        .as_array()?
        .iter()
        .find(|a| a["name"].as_str().is_some_and(|s| key(s) == normalized))?["id"]
        .as_str()?;
    related(&c, id, normalized)
}

fn related(c: &Client, id: &str, normalized: &str) -> Option<Vec<String>> {
    let algorithm = "session_based_days_7500_session_300_contribution_3_threshold_10_limit_100_filter_True_skip_30";
    let result = query(
        c.get("https://labs.api.listenbrainz.org/similar-artists/json")
            .query(&[("artist_mbids", id), ("algorithm", algorithm)]),
        false,
    )?;
    let mut seen = std::collections::HashSet::from([normalized.to_string()]);
    Some(
        result
            .as_array()?
            .iter()
            .filter_map(|r| r["name"].as_str())
            .filter(|s| s.len() <= 96 && key(s).len() >= 2 && seen.insert(key(s)))
            .take(8)
            .map(String::from)
            .collect(),
    )
}
