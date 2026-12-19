//! Session feedback for online radio. Keep aggregate changes, not event logs.
//! The first six dimensions are mood cues, the last two are duration and
//! acoustic/electronic tags. These are metadata proxies, not measured audio.
use crate::{
    library::Library,
    lyrics::key,
    mood::{self, Mood},
    youtube::Video,
};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub type Features = [f32; 8];
pub fn features(v: &Video) -> Features {
    let mut x = [0.; 8];
    if let Some(m) = mood::classify(&v.title) {
        x[m as usize] = 1.;
    }
    let s = v
        .duration
        .split(':')
        .fold(0., |t, s| 60. * t + s.parse::<f32>().unwrap_or_default());
    x[6] = if s > 0. { (s / 360.).min(1.) } else { 0.55 };
    let name = key(&v.title);
    x[7] = if ["acoustic", "piano", "guitar"]
        .iter()
        .any(|k| name.contains(k))
    {
        1.
    } else if ["edm", "remix", "vinahouse"]
        .iter()
        .any(|k| name.contains(k))
    {
        -1.
    } else {
        0.
    };
    x
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Action {
    #[default]
    Pick,
    Skip,
    Auto,
    Loop,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Outcome {
    Replay,
    Completed,
    Early,
    Middle,
    Late,
    Override,
    Abandoned,
}
fn outcome(action: Action, secs: f32, ratio: f32, replay: bool, passive: bool) -> Outcome {
    use Outcome::*;
    if action == Action::Loop {
        return Abandoned;
    }
    if replay {
        return Replay;
    }
    if action == Action::Auto {
        return if passive || ratio < 0.9 {
            Abandoned
        } else {
            Completed
        };
    }
    if action == Action::Pick {
        return Override;
    }
    if secs < 30. || ratio < 0.2 {
        Early
    } else if ratio < 0.6 {
        Middle
    } else if ratio < 0.9 {
        Late
    } else {
        Completed
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Change {
    total: Features,
    weight: f32,
    artists: Vec<String>,
    day: u64,
}
fn today() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 86400
}
impl Change {
    fn decay(&mut self) {
        let now = today();
        let factor = 0.995_f32.powf(now.saturating_sub(self.day) as f32);
        self.weight *= factor;
        for d in &mut self.total {
            *d *= factor;
        }
        self.day = now;
    }
    fn add(&mut self, from: Features, to: Features, artist: String) {
        self.decay();
        if !artist.is_empty() && self.artists.len() < 3 && !self.artists.contains(&artist) {
            self.artists.push(artist);
        }
        self.weight += 1.;
        for i in 0..8 {
            self.total[i] += to[i] - from[i];
        }
    }
    // Ridge solution for a constant offset = sum(differences)/(n+lambda).
    fn apply(&self, mut x: Features) -> Features {
        if self.artists.len() >= 3 {
            for (i, d) in self.total.iter().enumerate() {
                x[i] += (*d / (self.weight + 6.)).clamp(-0.4, 0.4);
            }
        }
        x
    }
}
#[derive(Default, Serialize, Deserialize)]
struct Model {
    changes: [Change; 6],
}
struct Playing {
    id: String,
    artist: String,
    x: Features,
    heard: f32,
    duration: f32,
    passive: bool,
    replay: bool,
    last_pos: f32,
}
#[derive(Default)]
pub struct Taste {
    model: Model,
    playing: Option<Playing>,
    previous: Option<(String, Instant)>,
    last: Option<Instant>,
    state: Option<Outcome>,
    pending: Option<(Outcome, Features, String)>,
    pub avoid: Option<(String, Features, f32)>,
    loaded: bool,
}
const CONFIG: &str = "radio-transitions-v1";
impl Taste {
    pub fn reset(&mut self, db: &Library) {
        *self = Self::default();
        if let Err(e) = db.save_online(CONFIG, &self.model) {
            eprintln!("Không lưu được gợi ý: {e}");
        }
    }
    pub fn start(&mut self, db: &Library, v: &Video, duration: Option<Duration>, action: Action) {
        if !self.loaded {
            self.model = db.online_data(CONFIG).unwrap_or_default();
            for change in &mut self.model.changes {
                change.decay();
            }
            self.loaded = true;
        }
        self.last = None;
        self.state = None;
        self.avoid = None;
        self.pending = None;
        let id = v.url();
        if let Some(prev) = self.playing.take() {
            let replayed = action == Action::Pick
                && self
                    .previous
                    .as_ref()
                    .is_some_and(|(old, t)| old == &id && t.elapsed() < Duration::from_secs(60));
            self.previous = Some((prev.id.clone(), Instant::now()));
            let ratio = (prev.heard / prev.duration.max(1.)).min(1.);
            let state = outcome(
                action,
                prev.heard,
                ratio,
                prev.id == id || prev.replay || replayed,
                prev.passive,
            );
            if state != Outcome::Abandoned {
                self.state = Some(state);
                let strength = match state {
                    Outcome::Early => 1.,
                    Outcome::Middle => 0.65,
                    Outcome::Late => 0.25,
                    _ => 0.,
                };
                if strength > 0. {
                    self.avoid = Some((prev.artist.clone(), prev.x, strength));
                }
                self.pending = Some((state, prev.x, prev.artist));
            }
        }
        self.playing = Some(Playing {
            id,
            artist: key(&v.artist),
            x: features(v),
            heard: 0.,
            duration: duration.unwrap_or_default().as_secs_f32(),
            passive: matches!(action, Action::Auto | Action::Loop),
            replay: false,
            last_pos: 0.,
        });
    }
    pub fn tick(&mut self, db: &Library, active: bool, pos: Duration, speed: f32) {
        let Some(p) = &mut self.playing else { return };
        let now = Instant::now();
        if !active {
            self.last = None;
            return;
        }
        if let Some(last) = self.last.replace(now) {
            p.heard += (now - last).as_secs_f32().min(1.) * speed;
        }
        let pos = pos.as_secs_f32();
        if p.last_pos > p.duration * 0.85 && pos < 5. && p.last_pos > 20. && p.duration > 0. {
            p.replay = true;
            p.passive = false;
        }
        p.last_pos = pos;
        // Wait for actual listening to the destination. A rapid skip chain
        // never teaches the model to prefer the rejected intermediate track.
        if p.heard >= (p.duration * 0.5).clamp(8., 20.)
            && let Some((s, x, artist)) = self.pending.take()
        {
            self.model.changes[s as usize].add(x, p.x, artist);
            if let Err(e) = db.save_online(CONFIG, &self.model) {
                eprintln!("Không lưu được gợi ý: {e}");
            }
        }
    }
    pub fn target(&self, v: &Video, mood: Option<Mood>) -> Features {
        let mut x = features(v);
        if let Some(s) = self.state {
            x = self.model.changes[s as usize].apply(x);
        }
        if let Some(m) = mood {
            x[m as usize] += 0.7;
        }
        x
    }
}

#[test]
fn terminal_states_are_distinct() {
    use Outcome::*;
    for (s, r, expected) in [
        (12., 0.1, Early),
        (40., 0.3, Middle),
        (150., 0.8, Late),
        (190., 0.98, Completed),
    ] {
        assert_eq!(outcome(Action::Skip, s, r, false, false), expected);
    }
    assert_eq!(outcome(Action::Pick, 4., 0.1, false, false), Override);
    assert_eq!(outcome(Action::Pick, 180., 1., true, false), Replay);
    assert_eq!(outcome(Action::Auto, 180., 1., false, true), Abandoned);
    assert_eq!(outcome(Action::Loop, 180., 1., true, false), Abandoned);
}
#[test]
fn learns_bounded_changes_only_after_artist_diversity() {
    let mut c = Change::default();
    for a in ["one", "one", "two"] {
        c.add([0.; 8], [1.; 8], a.into());
    }
    assert_eq!(c.apply([0.; 8]), [0.; 8]);
    c.add([0.; 8], [1.; 8], "three".into());
    assert_eq!(c.apply([0.; 8]), [0.4; 8]);
}
#[test]
fn delayed_feedback_persists_and_can_be_erased() {
    let db = Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let video = |title: &str| {
        serde_json::from_value::<Video>(serde_json::json!({
            "id":title,"source":"YouTube","title":title,"artist":"Artist","duration":"3:00"
        }))
        .unwrap()
    };
    let mut t = Taste::default();
    let duration = Some(Duration::from_secs(180));
    t.start(&db, &video("Chill"), duration, Action::Pick);
    t.start(&db, &video("EDM"), duration, Action::Skip);
    assert_eq!(t.state, Some(Outcome::Early));
    t.start(&db, &video("Chill"), duration, Action::Pick);
    assert_eq!(t.state, Some(Outcome::Replay));
    t.playing.as_mut().unwrap().heard = 21.;
    t.tick(&db, true, Duration::from_secs(21), 1.);
    let saved: Model = db.online_data(CONFIG).unwrap();
    assert_eq!(saved.changes[Outcome::Replay as usize].weight, 1.);
    assert_eq!(saved.changes[Outcome::Early as usize].weight, 0.);
    t.reset(&db);
    let cleared: Model = db.online_data(CONFIG).unwrap();
    assert!(cleared.changes.iter().all(|c| c.weight == 0.));
}
