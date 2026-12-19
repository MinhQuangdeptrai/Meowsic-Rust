//! Three time scales, listening context, collaborative graph and Daily Mix clusters.
use super::*;
use listening::{Model, Outcome::*};
#[derive(Default)]
pub(super) struct Stat {
    pub pos: f32,
    pub neg: f32,
    pub plays: f32,
    pub mean: f32,
    pub ucb: f32,
}
#[derive(Default)]
pub(crate) struct Profile {
    pub(super) long: Vector,
    pub(super) recent: Vector,
    pub(super) session: Vector,
    pub(super) context: Vector,
    pub(super) strength: f32,
    pub(super) clusters: Vec<Vector>,
    pub(super) stats: HashMap<String, Stat>,
    pub(super) disliked: HashSet<String>,
    pub(super) blocked: Vec<Signature>,
    pub(super) played: HashSet<String>,
    pub(super) liked: HashSet<String>,
    pub(super) cooldown: HashSet<String>,
    pub(super) top: Vec<String>,
    pub(super) genres: Vec<String>,
    pub(super) intent: intent::Intent,
    pub(super) alpha: f32,
    pub(super) explore: f32,
    links: HashMap<String, Vector>,
    recent_artists: Vec<String>,
    styles: HashMap<String, Vector>,
    cluster_seeds: Vec<String>,
    public_artists: HashSet<String>,
}

fn top(v: &Vector, prefix: &str, limit: usize) -> Vec<String> {
    let mut rows = v
        .iter()
        .filter(|(k, x)| k.starts_with(prefix) && **x > 0.)
        .collect::<Vec<_>>();
    rows.sort_by(|(a, x), (b, y)| y.total_cmp(x).then(a.cmp(b)));
    rows.into_iter()
        .take(limit)
        .map(|(k, _)| k[prefix.len()..].to_string())
        .collect()
}
impl Profile {
    pub fn cold(&self) -> bool {
        self.long.is_empty()
    }
    pub fn inferred_mood(&self) -> Option<Mood> {
        self.intent.mood.map(|i| Mood::ALL[i])
    }
    pub fn seed_query(&self, seed: &Video, choice: Option<Mood>) -> Option<String> {
        let f = Features::new(&Song::video(seed));
        let genre = if self.strength >= 0.2 {
            top(&self.context, "g:", 1).pop()
        } else {
            None
        };
        let key = genre
            .as_deref()
            .or_else(|| f.genres.first().copied())
            .or_else(|| self.genres.first().map(String::as_str));
        let query = choice
            .or(self.inferred_mood())
            .map(|m| catalog::PROBES[m as usize])
            .or_else(|| {
                catalog::GENRES
                    .iter()
                    .find(|g| Some(g.0) == key)
                    .map(|g| g.1)
            })?;
        Some(if seed.is_vpop() && !query.contains("việt") {
            format!("{query} Việt")
        } else {
            query.into()
        })
    }
    fn edge(&mut self, a: &str, b: &str, w: f32) {
        if !a.is_empty() && !b.is_empty() && a != b {
            *self
                .links
                .entry(a.into())
                .or_default()
                .entry(b.into())
                .or_default() += w;
        }
    }
    fn accumulate(&mut self, f: &Features, weights: [f32; 3]) {
        add(&mut self.long, &f.vec, weights[0]);
        add(&mut self.recent, &f.vec, weights[1]);
        add(&mut self.session, &f.vec, weights[2]);
        if weights[0] > 0. {
            for a in &f.artists {
                let style = self.styles.entry(a.clone()).or_default();
                for (k, x) in &f.vec {
                    if ["g:", "m:", "e:", "v:"].iter().any(|p| k.starts_with(p)) {
                        *style.entry(k.clone()).or_default() += x * weights[0];
                    }
                }
            }
        }
    }
    pub(super) fn build(
        model: &Model,
        likes: &[Song],
        history: &[Song],
        lists: &[Vec<Song>],
        now: u64,
        offset: i64,
    ) -> Self {
        let mut p = Self::default();
        let mut skips = HashMap::<String, usize>::new();
        let mut seeds = HashSet::new();
        let mut observations = 0.;
        let mut recent = Vec::new();
        for (i, s) in model.signals.iter().enumerate() {
            let f = Features::new(&s.song);
            let age = now.saturating_sub(s.at);
            let decay = |hours: f32| 0.5f32.powf(age as f32 / (3600. * hours));
            let weight = s.weight();
            p.accumulate(&f, [35. * 24., 7. * 24., 3.].map(|h| weight * decay(h)));
            seeds.insert(&s.song.id);
            p.played.insert(s.song.id.clone());
            if age <= 72 * 3600 && i < 20 {
                p.cooldown.insert(s.song.id.clone());
            }
            p.intent.observe(s, &f, i, now, offset);
            let a = f.primary();
            if s.song.source != "local" {
                p.public_artists.insert(a.into());
            }
            if !a.is_empty() {
                let st = p.stats.entry(a.into()).or_default();
                let [c, r, l, m, e] = s.counts.map(|n| n as f32);
                st.pos += (c + 1.8 * r + 0.35 * l) * decay(840.);
                st.neg += (1.2 * e + 0.5 * m) * decay(840.);
                st.plays += c + r + l + m + e;
                observations += c + r + l + m + e;
                if e == 0. || c + r + l > 0. {
                    recent.push(a.to_owned());
                }
            }
            if i < 5 && age < 2700 {
                if matches!(s.last, Mid | Early) {
                    *skips.entry(a.into()).or_default() += 1;
                    p.blocked.push(Signature::of(&s.song));
                } else {
                    let w = match s.last {
                        Complete => 1.,
                        Repeat => 1.5,
                        _ => 0.22,
                    } * (1. - i as f32 * 0.14)
                        * (1. - age as f32 / 2700.);
                    add(&mut p.context, &f.style, w);
                    p.strength += w;
                }
            }
        }
        p.intent.infer();
        p.strength = (p.strength * 0.23).min(0.56);
        normalize(&mut p.context);
        for (from, to, count) in &model.edges {
            p.edge(from, to, *count as f32);
            p.edge(to, from, *count as f32 * 0.45);
        }
        let mut saved = 0usize;
        for (group, tracks) in std::iter::once((0, likes))
            .chain(lists.iter().map(|v| (1, v.as_slice())))
            .chain(std::iter::once((2, history)))
        {
            let mut prev = Vec::<String>::new();
            for (idx, s) in tracks.iter().enumerate() {
                let f = Features::new(s);
                let a = f.primary();
                if s.source != "local" {
                    p.public_artists.insert(a.into());
                }
                seeds.insert(&s.id);
                for (i, x) in f.artists.iter().enumerate() {
                    for y in &f.artists[i + 1..] {
                        p.edge(x, y, 0.7);
                        p.edge(y, x, 0.7);
                    }
                }
                let i = idx as f32;
                match group {
                    0 => {
                        p.liked.insert(s.id.clone());
                        let w = 2.2 * (1. - 0.013 * i).max(0.42);
                        p.accumulate(
                            &f,
                            [
                                w,
                                w * 0.85,
                                if idx < 5 {
                                    1.21 * (1. - i * 0.15).max(0.4)
                                } else {
                                    0.
                                },
                            ],
                        );
                        if !a.is_empty() {
                            let stat = p.stats.entry(a.into()).or_default();
                            stat.pos += w;
                            stat.plays += 1.;
                            observations += 1.;
                        }
                    }
                    1 => {
                        for (j, other) in prev.iter().rev().take(4).enumerate() {
                            let w = 0.85 / (j + 1) as f32;
                            p.edge(other, a, w);
                            p.edge(a, other, w);
                        }
                        prev.push(a.into());
                        if saved < 60 {
                            let w = (1. - saved as f32 * 0.01).max(0.4);
                            p.accumulate(&f, [1.6 * w, 0.8 * w, 0.]);
                            if !a.is_empty() {
                                p.stats.entry(a.into()).or_default().pos += 1.1 * w;
                            }
                            saved += 1;
                        }
                    }
                    _ => {
                        if idx < 20 {
                            p.cooldown.insert(s.id.clone());
                        }
                        let w = (1. - i * 0.012).max(0.35);
                        let boost = if idx < 6 {
                            (1. - i * 0.16).max(0.3)
                        } else {
                            0.
                        };
                        let weights = if p.played.insert(s.id.clone()) {
                            [0.55 * w, 0.75 * w, 0.95 * boost]
                        } else {
                            [0., 0., 0.45 * boost]
                        };
                        p.accumulate(&f, weights);
                        recent.push(a.into());
                    }
                }
            }
        }
        normalize(&mut p.long);
        normalize(&mut p.recent);
        normalize(&mut p.session);
        if p.session.is_empty() {
            p.session = p.recent.clone();
        }
        for (a, st) in &mut p.stats {
            st.mean = (st.pos + 1.2) / (st.pos + st.neg + 2.2);
            st.ucb = ((2f32 + observations).ln() / (1. + st.plays)).sqrt();
            if st.neg >= 1.8 && st.mean < 0.34 {
                p.disliked.insert(a.clone());
            }
        }
        for (k, x) in &p.long {
            if let Some(a) = k.strip_prefix("a:")
                && *x <= -0.15
            {
                p.disliked.insert(a.into());
            }
        }
        p.disliked
            .extend(skips.into_iter().filter(|(_, n)| *n >= 2).map(|x| x.0));
        for a in recent {
            if !a.is_empty() && !p.disliked.contains(&a) && !p.recent_artists.contains(&a) {
                p.recent_artists.push(a);
            }
            if p.recent_artists.len() == 6 {
                break;
            }
        }
        let mut edges = 0;
        p.links.retain(|_, row| {
            let sum: f32 = row.values().sum();
            if sum < 1.35 {
                return false;
            }
            for x in row.values_mut() {
                *x /= sum;
            }
            edges += row.len();
            true
        });
        if edges > 0 {
            let transitions = model.edges.iter().map(|x| x.2 as f32).sum::<f32>();
            p.alpha = 0.62 * ((transitions + edges as f32 * 0.5) / 25.).min(1.);
        }
        p.genres = top(&p.long, "g:", 5);
        p.top = top(&p.long, "a:", 12);
        p.top.retain(|a| !p.disliked.contains(a));
        p.cluster();
        p.top.truncate(5);
        let (mut plays, mut good) = (0., 0.);
        for s in &model.signals {
            if let Some(a) = features::artists(&s.song).first()
                && !p.top.contains(a)
            {
                plays += s.counts.iter().sum::<u32>() as f32;
                good += s.counts[..3].iter().sum::<u32>() as f32;
            }
        }
        p.explore = if seeds.len() < 5 {
            0.35
        } else if plays < 6. {
            0.22
        } else {
            0.12 + 0.22 * good / plays
        };
        p
    }
    fn link(&self, a: &str, b: &str) -> f32 {
        self.links
            .get(a)
            .and_then(|m| m.get(b))
            .copied()
            .unwrap_or_default()
    }
    fn cluster(&mut self) {
        for v in self.styles.values_mut() {
            normalize(v);
        }
        let mut used = HashSet::new();
        let empty = Vector::new();
        for a in &self.top {
            if !used.insert(a) {
                continue;
            }
            let style = self.styles.get(a).unwrap_or(&empty);
            let mut peers = self
                .top
                .iter()
                .filter(|b| !used.contains(b))
                .map(|b| {
                    (
                        b,
                        self.link(a, b) * 1.4
                            + self.link(b, a)
                            + dot(style, self.styles.get(b).unwrap_or(&empty)) * 0.65,
                    )
                })
                .filter(|x| x.1 >= 0.16)
                .collect::<Vec<_>>();
            peers.sort_by(|a, b| b.1.total_cmp(&a.1));
            let mut v = style.clone();
            for (b, _) in peers.into_iter().take(3) {
                used.insert(b);
                add(&mut v, self.styles.get(b).unwrap_or(&empty), 1.);
            }
            for (k, x) in &self.long {
                if (k.starts_with("e:") || k.starts_with("v:")) && *x > 0. {
                    *v.entry(k.clone()).or_default() += x * 0.3;
                }
            }
            normalize(&mut v);
            self.clusters.push(v);
            self.cluster_seeds.push(a.clone());
            if self.clusters.len() == 4 {
                break;
            }
        }
        self.styles = Default::default();
    }
    pub(super) fn co_listen(&self, f: &Features) -> f32 {
        let norm: f32 = (1..=self.recent_artists.len()).map(|i| 1. / i as f32).sum();
        if norm == 0. {
            return 0.;
        }
        f.artists
            .iter()
            .map(|a| {
                self.recent_artists
                    .iter()
                    .enumerate()
                    .map(|(i, b)| self.link(b, a) / (i + 1) as f32)
                    .sum::<f32>()
                    / norm
            })
            .fold(0., f32::max)
    }
    pub fn queries(&self, round: usize, choice: Option<Mood>) -> Vec<String> {
        let mut result = Vec::new();
        if let Some(i) = choice.map(|m| m as usize).or(self.intent.mood) {
            result.push(catalog::PROBES[i].into());
        }
        if let Some(g) = self.genres.get(round % self.genres.len().max(1))
            && let Some(row) = catalog::GENRES.iter().find(|r| r.0 == g)
        {
            result.push(row.1.into());
        }
        if let Some(a) = self
            .cluster_seeds
            .get(round % self.cluster_seeds.len().max(1))
            && self.public_artists.contains(a)
        {
            let moods = top(&self.clusters[round % self.clusters.len()], "m:", 1);
            result.push(format!(
                "{a} {}",
                moods.first().map_or("nhạc hay", String::as_str)
            ));
        }
        let mut neighbors = Vector::new();
        for (i, a) in self.top.iter().enumerate() {
            if let Some(row) = self.links.get(a) {
                add(&mut neighbors, row, 1. / (i + 1) as f32);
            }
        }
        if let Some(a) = top(&neighbors, "", 12).into_iter().find(|a| {
            !self.top.contains(a) && !self.disliked.contains(a) && self.public_artists.contains(a)
        }) {
            result.push(format!("{a} nhạc hay"));
        }
        result.truncate(3);
        result
    }
}
