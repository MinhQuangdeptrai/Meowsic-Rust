//! Port of Meowsic PC public/listeningIntent.js. Only explicit mood selections teach labels.
use super::*;
use listening::{Outcome::*, Signal};
const DAY: u64 = 86400;
fn slot(t: u64, offset: i64) -> i64 {
    match (t as i64 + offset).rem_euclid(86400) / 3600 {
        5..=10 => 1,
        11..=13 => 2,
        14..=17 => 3,
        18..=21 => 4,
        _ => 0,
    }
}
#[derive(Default)]
pub(super) struct Intent {
    recent: [f32; 6],
    routine: [f32; 6],
    skips: [usize; 6],
    dates: HashSet<i64>,
    positives: usize,
    usual: usize,
    pub mood: Option<usize>,
    weight: f32,
    songs: HashMap<String, (usize, f32)>,
    artists: [HashMap<String, (u32, f32)>; 6],
}
impl Intent {
    pub fn observe(&mut self, s: &Signal, f: &Features, i: usize, now: u64, offset: i64) {
        let Some(age) = now.checked_sub(s.at) else {
            return;
        };
        let mut tags = f.tags;
        if let Some((m, v, t)) = s.vote
            && m < 6
            && t <= now
            && now - t < 90 * DAY
            && self.songs.len() < 200
        {
            let value = v * 0.5f32.powf((now - t) as f32 / (45. * DAY as f32));
            self.songs.insert(s.song.id.clone(), (m, value));
            if !f.primary().is_empty() {
                let vote = self.artists[m].entry(f.primary().into()).or_default();
                vote.0 += 1;
                vote.1 += value;
            }
            if v > 0. {
                tags[m] = 1.;
            }
        }
        if age >= 60 * DAY || tags == [0.; 6] {
            return;
        }
        let current = age < 2700 && i < 5;
        if !current && (age < 43200 || slot(s.at, offset) != slot(now, offset)) {
            return;
        }
        let w = match s.last {
            Complete => 1.,
            Repeat => 1.55,
            Late => 0.16,
            Mid => -0.65,
            Early => -1.,
        };
        let decay = if current {
            (1. - age as f32 / 2700.) * (1. - 0.14 * i as f32)
        } else {
            0.5f32.powf(age as f32 / (21. * DAY as f32))
        };
        if w >= 1. {
            if current {
                self.positives += 1;
            } else {
                self.usual += 1;
                self.dates.insert((s.at as i64 + offset).div_euclid(86400));
            }
        }
        for (k, t) in tags.iter().enumerate() {
            if current && w < 0. && *t >= 0.8 {
                self.skips[k] += 1;
            }
            let bucket = if current {
                &mut self.recent
            } else {
                &mut self.routine
            };
            bucket[k] += decay * w * t;
        }
    }
    fn avoid(&self, k: usize) -> bool {
        self.skips[k] >= 2 && self.recent[k] < -0.5
    }
    pub fn infer(&mut self) {
        let mut scores = [0.; 6];
        for (i, x) in scores.iter_mut().enumerate() {
            let prior = if self.usual >= 3 && self.dates.len() >= 2 {
                (self.routine[i] / self.usual as f32).max(0.)
            } else {
                0.
            };
            self.routine[i] = prior;
            *x = self.recent[i] + prior * if self.positives > 0 { 0.35 } else { 0.85 };
        }
        let mut order = [0, 1, 4, 5, 3, 2];
        order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
        let k = order[0];
        let r = self.recent[k];
        if self.avoid(k) {
            return;
        }
        self.weight = if r >= 0.9 && (self.positives >= 2 || r >= 1.35) {
            (0.19 * r + 0.13).min(0.58)
        } else if self.routine[k] >= 0.45 && r >= 0. {
            0.24
        } else {
            return;
        };
        if scores[k] - scores[order[1]] < 0.18 {
            self.weight *= 0.65;
        }
        self.mood = Some(k);
    }
    pub fn score(&self, id: &str, f: &Features, choice: Option<Mood>) -> (f32, bool, bool) {
        let tags = f.tags;
        let skipped = choice.is_none() && (0..6).any(|i| self.avoid(i) && tags[i] >= 0.8);
        let Some(k) = choice.map(|m| m as usize).or(self.mood) else {
            return (if skipped { -0.55 } else { 0. }, false, skipped);
        };
        let personal = self
            .songs
            .get(id)
            .filter(|x| x.0 == k)
            .map(|x| x.1)
            .or_else(|| {
                self.artists[k]
                    .get(f.primary())
                    .filter(|x| x.0 >= 2)
                    .map(|(count, sum)| (sum / *count as f32 * 0.7).clamp(-0.7, 0.7))
            })
            .unwrap_or_default();
        let fit = tags[k].max(personal.min(1.));
        let conflict = match k {
            2 => tags[0].max(tags[3]),
            0 | 1 | 3 => tags[2],
            5 => tags[1],
            _ => 0.,
        };
        let avoid = skipped || personal < -0.4;
        let weight = if choice.is_some() { 1. } else { self.weight };
        let delta = weight * (fit - 0.75 * conflict * (1. - fit) + personal.min(0.))
            - if avoid { 0.55 } else { 0. };
        (delta, fit >= 0.6 && !avoid, avoid)
    }
}
