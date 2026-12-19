//! Shared Rust port of Meowsic PC lib/recommendation.js (feed, radio, autoplay).
mod catalog;
mod features;
mod intent;
mod listening;
mod profile;
#[cfg(test)]
mod tests;
use crate::{
    library::Library,
    mood::Mood,
    youtube::{Source, Video},
};
use features::*;
pub(crate) use listening::Engine;
pub(crate) use profile::Profile;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

#[derive(Default)]
pub(crate) struct Candidate {
    pub related: bool,
    pub prior: f32,
}
struct Item {
    index: usize,
    feat: Features,
    score: f32,
    explore: f32,
    bucket: usize,
    recent: bool,
}

impl Profile {
    fn score(
        &self,
        s: &Song,
        seed: Option<&Features>,
        choice: Option<Mood>,
        c: Candidate,
        index: usize,
    ) -> Item {
        let f = Features::new(s);
        let long = dot(&self.long, &f.vec);
        let recent = dot(&self.recent, &f.vec);
        let session = dot(seed.map_or(&self.session, |v| &v.vec), &f.vec);
        let cluster = self
            .clusters
            .iter()
            .map(|v| dot(v, &f.vec))
            .fold(0., f32::max);
        let base = if seed.is_some() {
            0.50 * session + 0.30 * long + 0.20 * cluster.max(recent)
        } else {
            0.42 * long.max(cluster * 0.96) + 0.36 * session + 0.22 * recent
        };
        let content = (1. - self.strength) * base + self.strength * dot(&self.context, &f.style);
        let collab = (self.co_listen(&f) + if c.related { 0.26 } else { 0. }).min(1.);
        let stat = self.stats.get(f.primary());
        let bayes = stat.map_or(if c.related { 0.14 * 0.85 } else { 0. }, |x| {
            (x.mean - 0.5) * 0.32 + if x.mean >= 0.4 { 0.14 * x.ucb } else { 0. }
        });
        let mut score = self.alpha * collab + (1. - self.alpha) * content + bayes;
        let genres = seed.filter(|x| !x.genres.is_empty()).map(|x| &x.genres);
        let matched = f.genres.iter().any(|g| {
            genres.map_or_else(
                || self.genres.iter().any(|x| x == g),
                |tags| tags.contains(g),
            )
        });
        if matched {
            score += 0.14;
        } else if genres.is_some() && !f.genres.is_empty() {
            score -= 0.08;
        }
        let (delta, fit, avoid) = self.intent.score(&s.id, &f, choice);
        score = score * if choice.is_some() { 0.42 } else { 1. } + delta;
        let disliked = f.artists.iter().any(|a| self.disliked.contains(a));
        if disliked {
            score -= 0.65;
        }
        score += if self.liked.contains(&s.id) {
            0.08
        } else if self.played.contains(&s.id) {
            -0.08
        } else {
            0.12
        };
        let familiar = f.artists.iter().any(|a| self.top.contains(a));
        let bucket = if disliked || avoid || delta < -0.15 {
            2
        } else if !fit && !matched && !familiar && content < 0.30 {
            1
        } else {
            0
        };
        let explore = collab * 0.55 + content.max(0.) * 0.30 + stat.map_or(0.12, |s| s.ucb * 0.15);
        Item {
            index,
            feat: f,
            score: score + c.prior,
            explore: explore + c.prior,
            bucket,
            recent: self.cooldown.contains(&s.id),
        }
    }

    fn mix(
        &self,
        mut pool: Vec<Item>,
        seed: Option<&Features>,
        dial: u8,
        limit: usize,
        local: bool,
    ) -> Vec<usize> {
        let fresh = pool.iter().filter(|x| !x.recent).count();
        let exclude = fresh >= 8 || fresh * 2 >= pool.len();
        let max_per_artist = if pool.len() >= 16 { 2 } else { 3 };
        let mut buckets: [Vec<Item>; 4] = Default::default();
        for mut x in pool.drain(..) {
            if x.recent && (exclude || local) {
                if !local {
                    continue;
                }
                x.bucket = 3;
            }
            if x.bucket == 1 {
                x.score = x.explore;
            }
            buckets[x.bucket].push(x);
        }
        for b in &mut buckets {
            b.sort_by(|a, b| b.score.total_cmp(&a.score));
        }
        let mut selected = Vec::<Item>::new();
        let mut counts = HashMap::<String, usize>::new();
        let mut explored = 0;
        let ratio = ((if self.explore > 0. {
            self.explore
        } else {
            0.35
        }) + (dial as f32 - 40.) * 0.003)
            .clamp(0., 0.60);
        while selected.len() < limit {
            let n = selected.len();
            let explore = n >= 2 && explored < ((n + 1) as f32 * ratio).round() as usize;
            let order = if explore { [1, 0, 2, 3] } else { [0, 1, 2, 3] };
            let mut next = None;
            for &b in &order {
                let mut best = f32::NEG_INFINITY;
                for (i, c) in buckets[b].iter().take(24).enumerate() {
                    let artist = c.feat.primary();
                    if !artist.is_empty()
                        && (counts.get(artist).copied().unwrap_or(0) >= max_per_artist
                            || selected
                                .iter()
                                .rev()
                                .take(2)
                                .any(|p| p.feat.primary() == artist))
                    {
                        continue;
                    }
                    let similarity = selected
                        .iter()
                        .rev()
                        .take(4)
                        .map(|x| dot(&c.feat.vec, &x.feat.vec))
                        .fold(0., f32::max);
                    let score = if n == 0 {
                        c.score
                            - if seed.is_some_and(|s| !artist.is_empty() && s.primary() == artist) {
                                0.10
                            } else {
                                0.
                            }
                    } else {
                        0.74 * c.score - 0.26 * similarity
                    };
                    if score > best {
                        best = score;
                        next = Some((b, i));
                    }
                }
                if next.is_some() {
                    break;
                }
                // Avoid promoting a disliked artist just to enforce spacing.
                if b == order[1] && (!buckets[0].is_empty() || !buckets[1].is_empty()) {
                    break;
                }
            }
            let Some((b, i)) = next.or_else(|| {
                order
                    .into_iter()
                    .find(|&b| !buckets[b].is_empty())
                    .map(|b| (b, 0))
            }) else {
                break;
            };
            let item = buckets[b].remove(i);
            if b == 1 {
                explored += 1;
            }
            *counts.entry(item.feat.primary().into()).or_default() += 1;
            selected.push(item);
        }
        selected.into_iter().map(|x| x.index).collect()
    }

    pub fn online(
        &self,
        rows: &[Video],
        seed: Option<&Video>,
        choice: Option<Mood>,
        dial: u8,
        prior: impl Fn(usize, &Video) -> Candidate,
    ) -> Vec<Video> {
        let root = seed.map(Song::video);
        let seed_feat = root.as_ref().map(Features::new);
        let mut seen: Vec<Signature> = root.iter().map(Signature::of).collect();
        let mut pool = Vec::new();
        let mut ids = HashSet::new();
        for (i, v) in rows.iter().enumerate() {
            if !v.short_song()
                || !ids.insert(v.url())
                || seed.is_some_and(|s| s.url() == v.url() || s.is_vpop() && !v.is_vpop())
            {
                continue;
            }
            let s = Song::video(v);
            if s.secs < 45 || s.title.trim().is_empty() || noise(&s.title) {
                continue;
            }
            let sig = Signature::of(&s);
            if self
                .blocked
                .iter()
                .chain(&seen)
                .any(|other| sig.similar(other))
            {
                continue;
            }
            seen.push(sig);
            pool.push(self.score(&s, seed_feat.as_ref(), choice, prior(i, v), i));
        }
        self.mix(
            pool,
            seed_feat.as_ref(),
            dial,
            if seed.is_some() { 60 } else { 150 },
            false,
        )
        .into_iter()
        .map(|i| rows[i].clone())
        .collect()
    }
    pub fn local(
        &self,
        songs: &[(PathBuf, bool)],
        metadata: &[crate::metadata::Info],
        choice: Option<Mood>,
    ) -> Vec<usize> {
        // Only 30 picks can be displayed. Keep the best 30 plus the MMR
        // look-ahead window in each group, even for very large libraries.
        let mut buckets: [Vec<Item>; 4] = Default::default();
        for (i, (path, _)) in songs.iter().enumerate() {
            if path.as_os_str().as_encoded_bytes().starts_with(b"https://") {
                continue;
            }
            let song = Song::local(path, metadata.get(i));
            if !self.blocked.is_empty() {
                let sig = Signature::of(&song);
                if self.blocked.iter().any(|k| k.similar(&sig)) {
                    continue;
                }
            }
            let mut item = self.score(&song, None, choice, Candidate::default(), i);
            if item.recent {
                item.bucket = 3;
            }
            if item.bucket == 1 {
                item.score = item.explore;
            }
            let group = &mut buckets[item.bucket];
            let at = group.partition_point(|other| other.score >= item.score);
            if at < 54 {
                group.insert(at, item);
                group.truncate(54);
            }
        }
        self.mix(buckets.into_iter().flatten().collect(), None, 40, 30, true)
    }
}
fn noise(title: &str) -> bool {
    let t = title.to_lowercase();
    t.split(|c: char| !c.is_alphanumeric()).any(|w| {
        matches!(
            w,
            "teaser" | "trailer" | "karaoke" | "reaction" | "shorts" | "preview" | "tutorial"
        )
    }) || [
        "full album",
        "hậu trường",
        "behind the scenes",
        "tone nam",
        "tone nữ",
        "nhạc chuông",
        "review mv",
        "beat chuẩn",
        "beat gốc",
        "beat instrumental",
        "liên khúc dài",
    ]
    .iter()
    .any(|w| t.contains(w))
}

#[cfg(test)]
fn rank(
    songs: &[(PathBuf, bool)],
    history: &[usize],
    metadata: &[crate::metadata::Info],
    choice: Option<Mood>,
) -> Vec<usize> {
    let track = |i: usize| Song::local(&songs[i].0, metadata.get(i));
    let likes = songs
        .iter()
        .enumerate()
        .filter(|(_, s)| s.1)
        .map(|(i, _)| track(i))
        .collect::<Vec<_>>();
    let played = history.iter().copied().map(track).collect::<Vec<_>>();
    Profile::build(&Default::default(), &likes, &played, &[], 0, 0).local(songs, metadata, choice)
}
#[test]
fn new_tracks_first_and_artist_spacing() {
    let songs = vec![
        ("Đen - Một.mp3".into(), true),
        ("đen - Hai.mp3".into(), false),
        ("Vũ - Ba.mp3".into(), false),
        ("Đen - Bốn.wav".into(), false),
    ];
    assert_eq!(rank(&songs, &[0], &[], None), [1, 2, 3, 0]);
    assert!(rank(&[], &[], &[], None).is_empty());
    assert_eq!(rank(&songs[..1], &[0], &[], None), [0]);
    let tags = [crate::metadata::Info {
        artist: "Vũ".into(),
        ..Default::default()
    }];
    assert_eq!(rank(&songs, &[0], &tags, None)[0], 2);
    assert!(
        Song::local(std::path::Path::new("01 - Bài hát.mp3"), None)
            .artist
            .is_empty()
    );
}
#[test]
fn mood_prioritizes_matching_songs() {
    let tracks = vec![
        ("EDM remix.mp3".into(), true),
        ("Indie Chill.mp3".into(), false),
    ];
    assert_eq!(
        rank(&tracks, &[], &[], Some(crate::mood::Mood::Calm)),
        [1, 0]
    );
}
