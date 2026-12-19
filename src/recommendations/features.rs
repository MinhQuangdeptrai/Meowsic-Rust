//! Native equivalent of Meowsic PC extractFeatures, musicalStyle and songTitleSignature.
use super::{catalog::*, *};
use serde::{Deserialize, Serialize};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

pub(super) type Vector = HashMap<String, f32>;
pub(super) fn add(to: &mut Vector, from: &Vector, w: f32) {
    if w != 0. {
        for (k, v) in from {
            *to.entry(k.clone()).or_default() += v * w;
        }
    }
}
pub(super) fn normalize(v: &mut Vector) {
    let n = v.values().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0. {
        for x in v.values_mut() {
            *x /= n;
        }
    }
}
pub(super) fn dot(a: &Vector, b: &Vector) -> f32 {
    let (small, big) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    small
        .iter()
        .filter_map(|(k, x)| big.get(k).map(|y| x * y))
        .sum::<f32>()
        .clamp(-1., 1.)
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Song {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub secs: u64,
    pub source: String,
    pub tags: String,
}
impl Song {
    pub fn video(v: &Video) -> Self {
        let source = match v.source {
            Source::YouTube => "youtube",
            Source::SoundCloud => "soundcloud",
            Source::TikTok => "tiktok",
        };
        Self {
            id: v.url(),
            title: v.title.clone(),
            artist: v.artist.clone(),
            secs: v
                .duration
                .split(':')
                .try_fold(0u64, |a, s| {
                    a.checked_mul(60)?.checked_add(s.trim().parse().ok()?)
                })
                .unwrap_or_default(),
            source: source.into(),
            tags: String::new(),
        }
    }
    pub fn local(path: &std::path::Path, tag: Option<&crate::metadata::Info>) -> Self {
        let file = crate::title(path);
        let (artist, title) = file
            .split_once(" - ")
            .filter(|(a, _)| a.parse::<u32>().is_err())
            .unwrap_or(("", &file));
        Self {
            id: path.to_string_lossy().into_owned(),
            title: tag
                .filter(|t| !t.title.is_empty())
                .map_or(title, |t| &t.title)
                .into(),
            artist: tag
                .filter(|t| !t.artist.is_empty())
                .map_or(artist, |t| &t.artist)
                .into(),
            tags: tag
                .map(|t| format!("{} {}", t.genre, t.album))
                .unwrap_or_default(),
            source: "local".into(),
            secs: 0,
        }
    }
}
fn fold(text: &str) -> String {
    text.to_lowercase()
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .map(|c| {
            if c == 'đ' {
                'd'
            } else if c.is_alphanumeric() {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
pub(super) fn artists(song: &Song) -> Vec<String> {
    let mut text = song.artist.to_lowercase().replace(" - topic", "");
    let raw = song.title.to_lowercase();
    if let Some((left, _)) = raw.split_once(" - ")
        && (left.contains(" x ") || left.contains(" ft.") || left.contains(" feat."))
    {
        text.push(',');
        text.push_str(left);
    }
    for prefix in [" ft. ", " feat. ", "(ft. ", "(feat. ", " featuring "] {
        if let Some((_, tail)) = raw.split_once(prefix) {
            text.push(',');
            text.push_str(tail.split([')', ']', '|']).next().unwrap_or(""));
            break;
        }
    }
    for sep in [
        " ft. ",
        " ft ",
        " feat. ",
        " feat ",
        " featuring ",
        " prod. ",
        " prod by ",
        " x ",
        " × ",
        " with ",
        " vs ",
    ] {
        text = text.replace(sep, ",");
    }
    let mut result = Vec::new();
    for part in text.split([',', ';', '&', '/']) {
        let a = part
            .split_whitespace()
            .filter(|s| {
                !matches!(
                    *s,
                    "official"
                        | "channel"
                        | "record"
                        | "records"
                        | "entertainment"
                        | "music"
                        | "vevo"
                        | "studio"
                        | "media"
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        let name = a.trim_matches([' ', '-', '(', ')', '[', ']']);
        if !name.is_empty()
            && !matches!(
                name,
                "unknown"
                    | "unknown artist"
                    | "various artists"
                    | "youtube"
                    | "soundcloud"
                    | "topic"
                    | "audio"
                    | "tv"
                    | "nghệ sĩ không rõ"
            )
            && !result.iter().any(|s| s == name)
        {
            result.push(name.to_owned());
            if result.len() == 4 {
                break;
            }
        }
    }
    result
}

#[derive(Default)]
pub(super) struct Signature {
    compact: String,
    tokens: Vec<String>,
    artist: String,
}
impl Signature {
    pub fn of(song: &Song) -> Self {
        let (name, artist) = crate::lyrics::song_query(&song.title, &song.artist);
        let artist = fold(artist);
        let name = fold(name.split(['(', '[', '|']).next().unwrap_or(name));
        let name = name
            .strip_prefix(&format!("{artist} "))
            .or_else(|| name.strip_suffix(&format!(" {artist}")))
            .unwrap_or(&name);
        let tokens: Vec<_> = name
            .split_whitespace()
            .take_while(|s| !matches!(*s, "ft" | "feat" | "featuring" | "prod"))
            .filter(|s| {
                !matches!(
                    *s,
                    "official"
                        | "mv"
                        | "lyrics"
                        | "lyric"
                        | "karaoke"
                        | "audio"
                        | "video"
                        | "hd"
                        | "4k"
                        | "visualizer"
                        | "remix"
                        | "cover"
                        | "slowed"
                        | "reverb"
                        | "acoustic"
                        | "lofi"
                        | "version"
                        | "live"
                        | "instrumental"
                        | "sped"
                        | "up"
                )
            })
            .map(str::to_owned)
            .collect();
        let compact = if tokens.is_empty() {
            name.to_string()
        } else {
            tokens.concat()
        };
        Self {
            compact,
            tokens,
            artist,
        }
    }
    pub fn similar(&self, other: &Self) -> bool {
        let (a, b) = if self.compact.len() < other.compact.len() {
            (self, other)
        } else {
            (other, self)
        };
        if a.compact.is_empty() {
            return false;
        }
        if a.compact == b.compact {
            return a.compact.chars().count() >= 4 || a.artist == b.artist;
        }
        // Do not merge numbered parts of a series.
        if !a
            .tokens
            .iter()
            .filter(|t| t.parse::<u32>().is_ok())
            .eq(b.tokens.iter().filter(|t| t.parse::<u32>().is_ok()))
        {
            return false;
        }
        if a.compact.chars().count() >= 6 && b.compact.contains(&a.compact) {
            return true;
        }
        let shared = a
            .tokens
            .iter()
            .enumerate()
            .filter(|(i, t)| !a.tokens[..*i].contains(t) && b.tokens.contains(t))
            .count();
        shared >= 2
            && (shared * 100 >= 65 * (a.tokens.len() + b.tokens.len() - shared)
                || shared * 4 >= 3 * a.tokens.len().min(b.tokens.len()))
    }
}

// Index PC's phrase tables once. Scan at most five words per starting position
// rather than scanning the entire artist catalogue for every queue candidate.
enum Cue {
    Genre(usize, f32),
    Intent(usize),
    Soft,
}
static INDEX: std::sync::LazyLock<HashMap<&'static str, Vec<Cue>>> =
    std::sync::LazyLock::new(|| {
        let mut index = HashMap::<_, Vec<Cue>>::new();
        for (i, (_, _, tags, artists)) in GENRES.iter().enumerate() {
            for (terms, w) in [(tags, 1.), (artists, 0.9)] {
                for term in terms.split('|').filter(|s| !s.is_empty()) {
                    index.entry(term).or_default().push(Cue::Genre(i, w));
                }
            }
        }
        for (i, words) in INTENTS.iter().enumerate() {
            for w in words.split('|') {
                index.entry(w).or_default().push(Cue::Intent(i));
            }
        }
        for w in ["ballad", "bolero", "slowed"] {
            index.entry(w).or_default().push(Cue::Soft);
        }
        index
    });
fn classify(body: &str, hay: &str, vec: &mut Vector) -> ([f32; 6], Vec<&'static str>) {
    let mut scores = [0f32; GENRES.len()];
    let mut tags = [0f32; 6];
    let mut start = 0;
    let mut phrase = String::new();
    let words: Vec<_> = hay.split_whitespace().collect();
    for i in 0..words.len() {
        phrase.clear();
        for w in words.iter().skip(i).take(5) {
            if !phrase.is_empty() {
                phrase.push(' ');
            }
            phrase.push_str(w);
            let Some(cues) = INDEX.get(phrase.as_str()) else {
                continue;
            };
            for cue in cues {
                match *cue {
                    Cue::Genre(n, w) => scores[n] = scores[n].max(w),
                    Cue::Intent(n) if start + phrase.len() <= body.len() => tags[n] = 1.,
                    Cue::Soft if start + phrase.len() <= body.len() => {
                        tags[0] = tags[0].max(0.45);
                        tags[1] = tags[1].max(0.35);
                    }
                    _ => {}
                }
            }
        }
        start += words[i].len() + 1;
    }
    let mut genres = Vec::new();
    for ((genre, _, _, _), score) in GENRES.iter().zip(scores) {
        if score > 0. {
            genres.push(*genre);
            vec.insert(format!("g:{genre}"), 0.78 * score);
        }
    }
    (tags, genres)
}
pub(super) struct Features {
    pub artists: Vec<String>,
    pub vec: Vector,
    pub style: Vector,
    pub tags: [f32; 6],
    pub genres: Vec<&'static str>,
}
impl Features {
    pub fn primary(&self) -> &str {
        self.artists.first().map_or("", String::as_str)
    }
    pub fn new(song: &Song) -> Self {
        let mut vec = Vector::new();
        let artists = artists(song);
        for (i, a) in artists.iter().enumerate() {
            vec.insert(format!("a:{a}"), if i == 0 { 1. } else { 0.65 });
        }
        let body = fold(&format!("{} {}", song.title, song.tags));
        let hay = format!("{body} {}", fold(&song.artist));
        let (mut tags, genres) = classify(&body, &hay, &mut vec);
        if tags[2] > 0. {
            tags[0] *= 0.35;
            tags[1] *= 0.4;
            tags[3] *= 0.35;
        }
        let mut energy = match song.secs {
            1..=174 => 0.5,
            266.. => -0.5,
            _ => 0.,
        };
        let mut vibe = 0;
        let raw = format!("{} {} {}", song.title, song.tags, song.artist).to_lowercase();
        for &(keyword, mood) in MOODS {
            if !raw.contains(keyword) || vec.insert(format!("m:{mood}"), 0.58).is_some() {
                continue;
            }
            match mood {
                "remix" | "nonstop" | "edm" | "house" | "phonk" | "vinahouse" | "speed up"
                | "rap" | "hip-hop" | "rock" => energy += 1.,
                "acoustic" | "lofi" | "chill" | "ballad" | "piano" | "jazz" | "bolero"
                | "nhạc buồn" | "nhạc trịnh" | "slowed" => energy -= 1.,
                _ => {}
            }
            match mood {
                "remix" | "nonstop" | "edm" | "house" | "vinahouse" | "phonk" | "speed up"
                | "mashup" => vibe += 1,
                "nhạc buồn" | "ballad" | "slowed" | "lofi" | "nhạc trịnh" | "bolero" => {
                    vibe -= 1
                }
                _ => {}
            }
        }
        if energy > 0. {
            vec.insert("e:high".into(), 0.34);
        } else if energy < 0. {
            vec.insert("e:calm".into(), 0.34);
        } else {
            vec.insert("e:mid".into(), 0.238);
        }
        if vibe > 0 {
            vec.insert("v:party".into(), 0.30);
        } else if vibe < 0 {
            vec.insert("v:melancholic".into(), 0.30);
        } else if vec.contains_key("m:acoustic") || vec.contains_key("m:indie") {
            vec.insert("v:romantic".into(), 0.24);
        }
        if song.secs > 0 {
            vec.insert(
                match song.secs {
                    0..=149 => "d:short",
                    150..=300 => "d:mid",
                    _ => "d:long",
                }
                .into(),
                0.22,
            );
        }
        vec.insert(format!("s:{}", song.source), 0.12);
        normalize(&mut vec);
        let mut style: Vector = vec
            .iter()
            .filter(|(k, _)| !k.starts_with("d:") && !k.starts_with("s:") && *k != "e:mid")
            .map(|(k, v)| (k.clone(), if k.starts_with("a:") { v * 0.36 } else { *v }))
            .collect();
        normalize(&mut style);
        Self {
            artists,
            vec,
            style,
            tags,
            genres,
        }
    }
}
