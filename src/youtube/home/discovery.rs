//! Build a home mix independently of the search result list and manual queue.
use super::*;
use crate::lyrics::{key, song_query};
use std::collections::HashSet;
use std::sync::atomic::Ordering;

pub(super) const LIMIT: usize = 20;

pub(crate) fn identity(v: &Video) -> (String, String) {
    let (name, artist) = song_query(&v.title, &v.artist);
    let artist = artist.split(" & ").next().unwrap_or(artist);
    let artist = artist.split([',', '/']).next().unwrap_or(artist);
    let name = name.split(['(', '[']).next().unwrap_or(name);
    (key(name), key(artist))
}

pub(crate) fn eligible(v: &Video) -> bool {
    if !v.short_song() {
        return false;
    }
    let seconds = v.duration.split(':').fold(0, |t, s| {
        t * 60 + s.trim().parse::<u64>().unwrap_or_default()
    });
    if seconds < 90 {
        return false;
    }
    let title = v.title.to_lowercase();
    !title.split(|c: char| !c.is_alphanumeric()).any(|word| {
        matches!(
            word,
            "trailer"
                | "teaser"
                | "shorts"
                | "karaoke"
                | "cover"
                | "reaction"
                | "preview"
                | "snippet"
                | "promo"
                | "tutorial"
                | "kara"
        )
    }) && ![
        "behind the scenes",
        "hậu trường",
        "nhạc chuông",
        "dance practice",
        "viral clip",
        "behind the music",
        "reaction video",
        "phỏng vấn",
        "quảng cáo",
    ]
    .iter()
    .any(|s| title.contains(s))
}

pub(super) fn vietnamese_session(genre: &str, history: &[Video]) -> bool {
    genre == "V-Pop" || (genre == "Tất cả" && history.first().is_some_and(Video::is_vpop))
}

pub(super) fn queries(genre: &str, history: &[Video], round: usize) -> Vec<String> {
    if genre == "V-Pop" {
        return [
            "V-Pop official MV",
            "nhạc trẻ Việt official audio",
            "V-Pop ballad Việt",
            "V-Pop indie Việt live session",
        ]
        .map(String::from)
        .to_vec();
    }
    if genre != "Tất cả" {
        return [
            "official audio",
            "Việt Nam official MV",
            "music official video",
            "live session",
        ]
        .map(|tag| format!("{genre} {tag}"))
        .to_vec();
    }
    let vietnamese = vietnamese_session(genre, history);
    let mut queries = vec![
        "nhạc indie Việt official audio".to_owned(),
        "V Pop official MV".into(),
    ];
    let styles = if vietnamese {
        [
            "R&B Việt",
            "pop Việt Nam",
            "Acoustic Việt",
            "Hip Hop Việt",
            "V-Pop ballad",
            "Việt indie rock",
        ]
    } else {
        [
            "R&B Việt",
            "pop quốc tế",
            "Acoustic Việt",
            "Hip Hop Việt",
            "K-pop",
            "Việt indie rock",
        ]
    };
    for i in [round, round.wrapping_add(1)] {
        queries.push(format!("{} official audio", styles[i % styles.len()]));
    }
    // Match the mood of recent music without using the exact track title as a search.
    if let Some(m) = history
        .iter()
        .take(4)
        .filter(|v| !vietnamese || v.is_vpop())
        .find_map(|v| crate::mood::classify(&v.title))
    {
        queries[0] = if vietnamese {
            format!("V-Pop {} official audio", m.name())
        } else {
            format!("{} official audio", m.mixes()[round % 6])
        };
    }
    let mut bands = HashSet::new();
    for v in history
        .iter()
        .filter(|v| eligible(v) && (!vietnamese || v.is_vpop()))
    {
        let (_, artist) = song_query(&v.title, &v.artist);
        if !artist.trim().is_empty() && bands.insert(key(artist)) {
            queries.push(format!("{artist} official audio"));
            if bands.len() == 2 {
                break;
            }
        }
    }
    queries
}

// Interleave the ranked results from each query. A single history entry can only
// supply one artist, and previously displayed tracks are used as a last resort.
pub(super) fn mix(mut groups: Vec<Vec<Video>>, history: &[Video], shown: &[Video]) -> Vec<Video> {
    interleave(&mut groups, history, shown, true)
}
pub(super) fn personalized(
    mut groups: Vec<Vec<Video>>,
    history: &[Video],
    shown: &[Video],
    profile: &crate::recommendations::Profile,
    related: &HashSet<String>,
    mood: Option<crate::mood::Mood>,
    dial: u8,
) -> Vec<Video> {
    let rows = interleave(&mut groups, history, shown, false);
    let old: HashSet<_> = shown.iter().map(Video::url).collect();
    let mut artists = HashSet::new();
    profile
        .online(&rows, None, mood, dial, |i, v| {
            let prior =
                0.08 / (1. + i as f32 / 10.) - if old.contains(&v.url()) { 0.65 } else { 0. };
            crate::recommendations::Candidate {
                related: related.contains(&v.url()),
                prior,
            }
        })
        .into_iter()
        .filter(|v| artists.insert(identity(v).1))
        .collect()
}
fn interleave(
    groups: &mut [Vec<Video>],
    history: &[Video],
    shown: &[Video],
    one_per_artist: bool,
) -> Vec<Video> {
    let mut songs: HashSet<_> = history.iter().take(6).map(|v| identity(v).0).collect();
    let mut ids: HashSet<_> = history.iter().take(6).map(Video::url).collect();
    let mut artists = HashSet::new();
    let familiar: HashSet<_> = history.iter().map(|v| identity(v).1).collect();
    let old: HashSet<_> = shown.iter().map(Video::url).collect();
    let mut ranked = Vec::new();
    for (source, group) in groups.iter_mut().enumerate() {
        for (rank, v) in group.drain(..).filter(eligible).enumerate() {
            let (song, artist) = identity(&v);
            if song.is_empty() || artist.is_empty() {
                continue;
            }
            let priority = (
                old.contains(&v.url()),
                rank,
                !familiar.contains(&artist),
                source,
            );
            ranked.push((priority, song, artist, v));
        }
    }
    ranked.sort_by_key(|r| r.0);
    let mut results = Vec::new();
    for (_, song, artist, v) in ranked {
        if ids.contains(&v.url())
            || (one_per_artist && artists.contains(&artist))
            || songs.contains(&song)
        {
            continue;
        }
        ids.insert(v.url());
        artists.insert(artist);
        songs.insert(song);
        results.push(v);
    }
    results
}

pub(super) fn collect_groups(queries: &[String], cancel: &AtomicBool) -> Vec<Vec<Video>> {
    let mut groups = Vec::new();
    for batch in queries.chunks(4) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        std::thread::scope(|scope| {
            let jobs: Vec<_> = batch
                .iter()
                .map(|q| scope.spawn(|| search(q).unwrap_or_default()))
                .collect();
            groups.extend(jobs.into_iter().filter_map(|j| j.join().ok()));
        });
    }
    groups
}

pub(super) fn verify(slice: &[Video], cancel: &AtomicBool) -> Vec<Video> {
    std::thread::scope(|scope| {
        let jobs: Vec<_> = slice
            .chunks(slice.len().div_ceil(4).max(1))
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .take_while(|_| !cancel.load(Ordering::Relaxed))
                        .filter(|v| playback::Remote::open(Stream::Audio, &v.id, cancel).is_ok())
                        .cloned()
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        jobs.into_iter()
            .filter_map(|j| j.join().ok())
            .flatten()
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn track(name: &str, artist: &str) -> Video {
        Video {
            id: format!("{artist}:{name}"),
            source: Source::YouTube,
            artist: artist.into(),
            title: name.into(),
            duration: "4:00".into(),
            thumbnail: None,
            cover: Default::default(),
        }
    }
    #[test]
    fn vietnamese_session_excludes_international_seeds_but_allows_manual_switch() {
        let local = track("Ngày mưa", "Chillies");
        let pop = track("Yellow", "Coldplay");
        assert!(vietnamese_session("V-Pop", &[]));
        assert!(!vietnamese_session("Rock", std::slice::from_ref(&local)));
        assert!(!vietnamese_session("Tất cả", &[pop.clone(), local.clone()]));
        let history = [local, pop];
        for round in 0..6 {
            let q = queries("Tất cả", &history, round).join(" ");
            assert!(!q.contains("quốc tế") && !q.contains("K-pop") && !q.contains("Coldplay"));
            assert!(q.contains("Chillies"));
        }
    }
    #[test]
    fn vpop_queue_keeps_other_artists_even_if_foreign_mood_is_closer() {
        let mut first = track("Nhớ Em (Acoustic)", "Chillies");
        let foreign = track("Yellow (Acoustic)", "Coldplay");
        let second = track("Chúng Ta Của Hiện Tại", "Sơn Tùng M-TP");
        let third = track("Bước qua nhau", "Vũ.");
        let mut list = vec![
            foreign.clone(),
            track("[Vietsub] Hello", "Nhạc hay"),
            second,
            third,
        ];
        for source in [Source::YouTube, Source::SoundCloud, Source::TikTok] {
            first.source = source;
            list.iter_mut().for_each(|v| v.source = source);
            let queue = ordered(&first, &list);
            assert_eq!(
                queue.iter().map(|v| v.artist.as_str()).collect::<Vec<_>>(),
                ["Chillies", "Sơn Tùng M-TP", "Vũ."]
            );
            assert_eq!(ordered(&first, &list[..2]).len(), 1);
        }
        assert_eq!(ordered(&foreign, &[])[0].id, foreign.id);
    }
    #[test]
    fn single_listen_does_not_dominate() {
        let heard = track("Đại Lộ Mặt Trời", "Chillies");
        let history = [heard.clone()];
        let seeds = queries("Tất cả", &history, 0);
        assert!(seeds.len() >= 4);
        assert_eq!(seeds.iter().filter(|s| s.contains("Chillies")).count(), 1);
        assert!(!seeds.iter().any(|s| s.contains("Đại Lộ")));
        let mut clip = track("Một đoạn ngắn", "Youth Frame");
        clip.duration = "0:23".into();
        let groups = vec![
            vec![
                heard,
                track("Đại Lộ Mặt Trời (Official Audio)", "Other"),
                track("TRAILER Đại Lộ Mặt Trời", "Youth Frame"),
                track("Đại Lộ Mặt Trời - cover", "Heather"),
                clip,
                track("Tầng mây thứ 8", "CHILLIES"),
                track("Trên những đám mây", "Chillies - Topic"),
            ],
            vec![track("Tháng tư", "B"), track("Tháng năm", "C")],
            vec![track("Mùa hè", "D"), track("Mùa hè", "E")],
        ];
        let rows = mix(groups, &history, &[]);
        assert_eq!(rows.len(), 4);
        assert_eq!(
            rows.iter().filter(|v| identity(v).1 == "chillies").count(),
            1
        );
        assert!(!rows.iter().any(|v| key(&v.title).contains("dailomattroi")));
    }
    #[test]
    fn refresh_prefers_unseen_songs_and_respects_filter() {
        let previous = track("Old", "One");
        let rows = mix(
            vec![vec![
                previous.clone(),
                track("Fresh", "One"),
                track("Other", "Two"),
            ]],
            &[],
            &[previous],
        );
        assert_eq!(rows[0].title, "Fresh");
        assert!(queries("Rock", &rows, 3).iter().all(|q| q.contains("Rock")));
        assert_ne!(queries("Tất cả", &[], 0), queries("Tất cả", &[], 1));
    }
}
