//! Meowsic PC playback tracker and local listen signals. One aggregate per song.
use super::*;
use serde::{Deserialize, Serialize};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
const CONFIG: &str = "pc-listening-v1";

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub(super) enum Outcome {
    Complete,
    Repeat,
    Late,
    Mid,
    Early,
}
use Outcome::*;
fn classify(seconds: f32, total: u64, ended: bool) -> Outcome {
    if ended || total > 0 && seconds >= total as f32 * 0.85 {
        Complete
    } else if seconds < 10. {
        Early
    } else if seconds < 30. {
        Mid
    } else {
        Late
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Signal {
    pub song: Song,
    pub at: u64,
    pub counts: [u32; 5],
    pub last: Outcome,
    pub vote: Option<(usize, f32, u64)>,
}
impl Signal {
    pub fn weight(&self) -> f32 {
        let [complete, repeat, late, mid, early] = self.counts.map(|n| n as f32);
        let raw = complete.min(1.) + 2. * (repeat + (complete - 1.).max(0.)) + 0.3 * late
            - 0.35 * mid
            - 1.1 * early;
        raw.signum() * raw.abs().ln_1p()
    }
}
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Model {
    pub signals: Vec<Signal>,
    pub edges: Vec<(String, String, u32)>,
    last_artist: String,
}
impl Model {
    pub fn record(&mut self, song: Song, at: u64, outcome: Outcome, choice: Option<Mood>) {
        let mut counts = [0; 5];
        let mut vote = None;
        if let Some(i) = self.signals.iter().position(|s| s.song.id == song.id) {
            let old = self.signals.remove(i);
            counts = old.counts;
            vote = old.vote;
        }
        if let Some(m) = choice
            && outcome != Late
        {
            vote = Some((
                m as usize,
                match outcome {
                    Repeat => 1.5,
                    Complete => 1.,
                    Early => -1.,
                    Mid => -0.5,
                    Late => unreachable!(),
                },
                at,
            ));
        }
        counts[outcome as usize] += 1;
        if matches!(outcome, Complete | Repeat | Late) {
            let a = features::artists(&song)
                .into_iter()
                .next()
                .unwrap_or_default();
            if !a.is_empty() {
                let prev = std::mem::replace(&mut self.last_artist, a.clone());
                if !prev.is_empty() && prev != a {
                    let mut n = 1;
                    if let Some(i) = self
                        .edges
                        .iter()
                        .position(|(f, t, _)| f == &prev && t == &a)
                    {
                        n += self.edges.remove(i).2;
                    }
                    self.edges.insert(0, (prev, a, n));
                    self.edges.truncate(800);
                }
            }
        }
        self.signals.insert(
            0,
            Signal {
                song,
                at,
                counts,
                last: outcome,
                vote,
            },
        );
        self.signals.truncate(400);
    }
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
struct Playing {
    song: Song,
    choice: Option<Mood>,
    heard: f32,
    last: Option<Instant>,
}
impl Playing {
    fn tick(&mut self, active: bool) {
        let now = Instant::now();
        if let Some(last) = self.last.take() {
            self.heard += (now - last).as_secs_f32().min(2.);
        }
        if active {
            self.last = Some(now);
        }
    }
}
#[derive(Default)]
pub(crate) struct Engine {
    pub(super) model: Model,
    playing: Option<Playing>,
    pub profile: Arc<Profile>,
    pub dirty: bool,
    pub(super) built: u64,
}
impl Engine {
    pub fn restore(db: &Library, learn: bool) -> Self {
        Self {
            model: if learn {
                db.online_data(CONFIG).unwrap_or_default()
            } else {
                Model::default()
            },
            dirty: true,
            ..Default::default()
        }
    }
    pub fn reset(&mut self, db: &Library) {
        *self = Self {
            dirty: true,
            ..Default::default()
        };
        self.persist(db);
    }
    fn persist(&self, db: &Library) {
        if let Err(e) = db.save_online(CONFIG, &self.model) {
            eprintln!("Không lưu được gu nghe nhạc: {e}");
        }
    }
    pub fn tick(&mut self, active: bool) {
        if let Some(p) = &mut self.playing {
            p.tick(active);
        }
    }
    pub(super) fn start(&mut self, db: &Library, song: Song, choice: Option<Mood>) {
        let repeated = self
            .playing
            .as_ref()
            .is_some_and(|p| p.song.id == song.id && p.heard > 0.);
        self.finish(db, false, repeated);
        self.playing = Some(Playing {
            song,
            choice,
            heard: 0.,
            last: None,
        });
    }
    pub fn discard(&mut self) {
        self.playing = None;
    }
    pub fn finish(&mut self, db: &Library, ended: bool, repeat: bool) {
        let Some(mut p) = self.playing.take() else {
            return;
        };
        p.tick(false);
        if p.heard <= 0. && !ended {
            return;
        }
        let outcome = if repeat {
            Repeat
        } else {
            classify(p.heard, p.song.secs, ended)
        };
        self.model.record(p.song, now(), outcome, p.choice);
        self.persist(db);
        self.dirty = true;
    }
}
impl crate::Meowsic {
    pub(crate) fn track_started(&mut self, video: Option<&Video>) {
        if !self.prefs.learn_mood {
            return;
        }
        let mut song = if let Some(v) = video {
            Song::video(v)
        } else if let Some(i) = self.current {
            self.reco_song(i)
        } else {
            self.reco.finish(&self.db, false, false);
            return;
        };
        if let Some(duration) = self.audio.duration {
            song.secs = duration.as_secs();
        }
        self.reco.start(&self.db, song, self.listener.choice);
    }
    fn reco_song(&self, i: usize) -> Song {
        if let Some(v) = self.saved.get(&i) {
            return Song::video(v);
        }
        Song::local(&self.songs[i].0, self.metadata.rows.get(i))
    }
    pub(crate) fn sync_profile(&mut self) {
        let time = now();
        if !self.reco.dirty && time.saturating_sub(self.reco.built) < 300 {
            return;
        }
        let mut profile = Profile::default();
        if self.prefs.learn_mood {
            let likes = self
                .songs
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, (_, liked))| *liked)
                .take(50)
                .map(|(i, _)| self.reco_song(i))
                .collect::<Vec<_>>();
            let mut seen = HashSet::new();
            let history = self
                .home
                .recent
                .iter()
                .map(Song::video)
                .chain(
                    self.history
                        .iter()
                        .filter(|&&i| i < self.songs.len())
                        .map(|&i| self.reco_song(i)),
                )
                .filter(|s| seen.insert(s.id.clone()))
                .take(60)
                .collect::<Vec<_>>();
            let mut playlists = Vec::new();
            if !self.playlists.is_empty() {
                match self.db.recommendation_members() {
                    Ok(rows) => {
                        let mut prev = None;
                        for (id, i) in rows {
                            if i >= self.songs.len() {
                                continue;
                            }
                            if prev != Some(id) {
                                playlists.push(Vec::new());
                                prev = Some(id);
                            }
                            playlists.last_mut().unwrap().push(self.reco_song(i));
                        }
                    }
                    Err(e) => eprintln!("Không đọc được playlist: {e}"),
                }
            }
            profile = Profile::build(
                &self.reco.model,
                &likes,
                &history,
                &playlists,
                time,
                self.db.utc_offset(),
            );
        }
        self.reco.profile = Arc::new(profile);
        self.reco.dirty = false;
        self.reco.built = time;
        self.download.radio.invalidate();
    }
}

#[test]
fn pc_signal_thresholds_and_replay() {
    for (s, expected) in [
        (9.99, Early),
        (10., Mid),
        (29.9, Mid),
        (30., Late),
        (169.9, Late),
        (170., Complete),
    ] {
        assert_eq!(classify(s, 200, false), expected);
    }
    assert_eq!(classify(1., 200, true), Complete);
    let db = Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let mut e = Engine::default();
    let song = Song {
        artist: "Vũ".into(),
        title: "Mưa".into(),
        secs: 200,
        ..Default::default()
    };
    e.start(&db, song.clone(), Some(Mood::Blue));
    e.tick(false);
    e.start(&db, song.clone(), None);
    assert!(e.model.signals.is_empty());
    e.playing.as_mut().unwrap().heard = 25.;
    e.start(&db, song, None);
    e.finish(&db, true, false);
    let saved = Engine::restore(&db, true);
    assert_eq!(saved.model.signals[0].counts, [1, 1, 0, 0, 0]);
    assert!((saved.model.signals[0].weight() - 4f32.ln()).abs() < 0.0001);
    e.reset(&db);
    assert!(Engine::restore(&db, true).model.signals.is_empty());
}
