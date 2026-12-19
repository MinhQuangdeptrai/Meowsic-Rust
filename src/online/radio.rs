//! Online radio owns only the automatically generated part of the queue.
//! A dropped receiver makes stale results harmless after a new selection.
use super::{
    Download, Preview,
    taste::{self, Taste},
};
use crate::{
    library::Library,
    mood::Mood,
    preferences::Preferences,
    youtube::{
        Source, Video, eligible, identity,
        radio::{self, Cursor, Page},
    },
};
use eframe::egui;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

struct Job {
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<Page>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
#[derive(Default)]
pub struct Radio {
    pub taste: Taste,
    seed: Option<Video>,
    cursor: Cursor,
    job: Option<Job>,
    extra: Option<Job>,
    pub(super) cleared: bool,
    pub shuffled: bool,
    dial: Option<u8>,
    dirty: bool,
    ranks: HashMap<String, (usize, bool)>,
    recent: VecDeque<(String, String)>,
    empty: u8,
    waiting: Option<std::time::Instant>,
    pub failed: u8,
    added: usize,
}

impl Radio {
    pub fn clear(&mut self) {
        self.job = None;
        self.extra = None;
        self.cleared = true;
    }
    pub fn restart(&mut self) {
        let taste = std::mem::take(&mut self.taste);
        *self = Self {
            taste,
            ..Default::default()
        };
    }
    pub fn reset(&mut self, db: &Library) {
        self.taste.reset(db);
        self.dirty = true;
    }
    pub fn wait_for_page(&mut self) -> bool {
        if self.job.is_none() && self.extra.is_none() {
            return false;
        }
        self.waiting
            .get_or_insert_with(std::time::Instant::now)
            .elapsed()
            < Duration::from_secs(6)
    }
    pub fn status(&self) -> String {
        if self.cleared {
            return "Đã dừng thêm bài".into();
        }
        if self.job.is_some() {
            return "Đang tìm bài cùng gu…".into();
        }
        if self.added == 0 && self.empty > 0 {
            return "Chưa có bài mới phù hợp".into();
        }
        if self.added > 0 {
            let source = match self.seed.as_ref().map(|v| v.source) {
                Some(Source::SoundCloud) => "SoundCloud",
                _ => "YouTube",
            };
            return format!("Radio {source} · +{} bài", self.added);
        }
        String::new()
    }
    pub fn started(
        &mut self,
        v: &Video,
        action: super::Action,
        db: &Library,
        duration: Option<Duration>,
        learn: bool,
    ) {
        if learn {
            self.taste.start(db, v, duration, action);
        }
        if action == super::Action::Pick && self.seed.as_ref().is_some_and(|s| s.id != v.id) {
            self.restart();
        }
        if self
            .seed
            .as_ref()
            .is_some_and(|s| s.is_vpop() != v.is_vpop())
        {
            self.restart();
        }
        self.dirty = true;
        self.empty = 0;
        self.failed = 0;
        self.waiting = None;
    }
    fn spawn(ctx: &egui::Context, fetch: impl FnOnce(&AtomicBool) -> Page + Send + 'static) -> Job {
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let job = Job {
            cancel: cancel.clone(),
            rx,
        };
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let page = fetch(&cancel);
            if tx.send(page).is_ok() {
                ctx.request_repaint();
            }
        });
        job
    }
    fn integrate(&mut self, list: &mut Vec<Video>, at: usize, page: Page) {
        self.cursor = page.next;
        let seed = &list[at];
        let source = if seed.source == Source::TikTok {
            Source::YouTube
        } else {
            seed.source
        };
        let vn = seed.is_vpop();
        let mut ids: HashSet<_> = list.iter().map(|v| v.id.clone()).collect();
        let mut names: HashSet<_> = list.iter().map(|v| identity(v).0).collect();
        names.extend(self.recent.iter().map(|p| p.0.clone()));
        let before = list.len();
        let mut fresh = vec![];
        for (extra, group) in [(false, page.native), (true, page.explore)] {
            for (i, v) in group.into_iter().enumerate() {
                if v.source != source || !eligible(&v) || (vn && !v.is_vpop()) {
                    continue;
                }
                let (name, artist) = identity(&v);
                if name.is_empty() || artist.is_empty() {
                    continue;
                }
                if !ids.insert(v.id.clone()) {
                    self.ranks.entry(v.id).or_insert((i, extra));
                    continue;
                }
                if !names.insert(name) {
                    continue;
                }
                self.ranks.insert(v.id.clone(), (i, extra));
                fresh.push(v);
            }
        }
        if !fresh.is_empty() {
            list.append(&mut fresh);
            self.empty = 0;
            self.added += list.len() - before;
            self.dirty = true;
        } else {
            self.empty += 1;
        }
    }

    pub fn invalidate(&mut self) {
        self.dirty = true;
    }
    fn rerank(
        &self,
        list: &mut Vec<Video>,
        at: usize,
        dial: u8,
        history: &[Video],
        mood: Option<Mood>,
        profile: &crate::recommendations::Profile,
    ) {
        let target = self.taste.target(&list[at], mood);
        let familiar: HashSet<_> = history
            .iter()
            .chain(&list[..=at])
            .map(|v| identity(v).1)
            .collect();
        let previous: HashSet<_> = history.iter().map(|v| identity(v).0).collect();
        let d = dial as f32 / 100.;
        let tail = list.split_off(at + 1);
        let mut ranked = profile.online(&tail, Some(&list[at]), mood, dial, |initial, v| {
            let (name, band) = identity(v);
            let (rank, extra) = self.ranks.get(&v.id).copied().unwrap_or((initial, false));
            let related = !extra && self.ranks.contains_key(&v.id);
            // Keep the source rank as a small tie breaker and the Rust discovery dial.
            let mut prior = 0.08 * (1. - (rank as f32 / 50.).min(1.));
            if extra {
                prior += 0.45 * (d - 0.65);
            }
            if familiar.contains(&band) {
                prior += 0.58 * (0.40 - d);
            }
            if previous.contains(&name) {
                prior -= 0.15;
            }
            let x = taste::features(v);
            let distance: f32 = target.iter().zip(x).map(|(a, b)| (a - b).powi(2)).sum();
            prior -= distance * 0.035;
            if let Some((a, rejected, strength)) = &self.taste.avoid {
                if a == &band {
                    prior -= 0.15 * strength;
                }
                if rejected[..6] == x[..6] && x[..6].contains(&1.) {
                    prior -= 0.08 * strength;
                }
            }
            crate::recommendations::Candidate { related, prior }
        });
        // With no taste evidence, keep the provider's highest eligible suggestion
        // by a different artist first. Never reinsert a filtered song.
        if profile.cold() && history.is_empty() && mood.is_none() {
            let artist = identity(&list[at]).1;
            if let Some((i, _)) = ranked
                .iter()
                .enumerate()
                .filter_map(|(i, v)| {
                    let &(rank, extra) = self.ranks.get(&v.id)?;
                    (!extra && identity(v).1 != artist).then_some((i, rank))
                })
                .min_by_key(|x| x.1)
            {
                ranked[..=i].rotate_right(1);
            }
        }
        list.extend(ranked);
    }
}

impl Download {
    pub fn update_radio(
        &mut self,
        ctx: &egui::Context,
        current: Option<&Preview>,
        prefs: &Preferences,
        history: &[Video],
        profile: &crate::recommendations::Profile,
        mood: Option<Mood>,
        enabled: bool,
    ) {
        if !enabled
            || self.fixed_order()
            || (!self.station() && (!prefs.autoplay || self.economical))
            || self.radio.cleared
        {
            self.radio.job = None;
            self.radio.extra = None;
            return;
        }
        if self.busy() {
            return;
        }
        let Some((_, mut at)) = self.queue(current) else {
            return;
        };
        if self.sequence[at].source == Source::TikTok && !self.station() {
            return;
        }
        let r = &mut self.radio;
        let dial = prefs.discovery;
        let changed = r.dial.replace(dial);
        if changed.is_some_and(|old| old != dial) {
            r.dirty = true;
            r.shuffled = false;
            if changed.is_some_and(|old| (old >= 60) != (dial >= 60)) {
                r.job = None;
                r.extra = None;
                r.cursor = Cursor::First;
                r.empty = 0;
            }
        }
        if let Some(job) = &r.job {
            match job.rx.try_recv() {
                Ok(page) => {
                    r.job = None;
                    r.integrate(&mut self.sequence, at, page);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    r.job = None;
                    r.empty = 2;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(extra) = &r.extra {
            match extra.rx.try_recv() {
                Ok(mut page) => {
                    r.extra = None;
                    if !page.explore.is_empty() {
                        page.next = r.cursor.clone();
                        let empty = r.empty;
                        r.integrate(&mut self.sequence, at, page);
                        r.empty = empty;
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => r.extra = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if r.dirty {
            r.dirty = false;
            if !r.shuffled {
                // Keep explicit requests ahead of the automatically ranked tracks.
                let end = (at + 1 + self.priority.len()).min(self.sequence.len());
                let pinned: Vec<_> = self.sequence.drain(at + 1..end).collect();
                r.rerank(
                    &mut self.sequence,
                    at,
                    dial,
                    if prefs.learn_mood { history } else { &[] },
                    mood,
                    profile,
                );
                self.sequence.splice(at + 1..at + 1, pinned);
            }
            if at > 24 {
                for v in self.sequence.drain(..at - 24) {
                    r.recent.push_front(identity(&v));
                }
                r.recent.truncate(120);
                at = 24;
            }
            // Only the generated queue is bounded. The full search stays available.
            if !r.ranks.is_empty() {
                self.sequence.truncate(at + 1 + self.priority.len() + 60);
            }
            r.ranks
                .retain(|id, _| self.sequence.iter().any(|v| &v.id == id));
        }
        if r.job.is_some() || r.empty >= 2 {
            return;
        }
        let left = self.sequence.len() - at - 1;
        if r.seed.is_some() && left > 5 && !matches!(r.cursor, Cursor::First) {
            return;
        }
        let current = &self.sequence[at];
        if matches!(r.cursor, Cursor::End) {
            if r.seed.as_ref().is_some_and(|s| s.id == current.id) {
                return;
            }
            r.cursor = Cursor::First;
            r.seed = None;
        }
        let seed = r.seed.get_or_insert_with(|| current.clone()).clone();
        if matches!(r.cursor, Cursor::First)
            && r.extra.is_none()
            && (dial >= 60 || mood.is_some() || left < 5)
            && seed.source != Source::TikTok
        {
            let track = seed.clone();
            let query = profile.seed_query(&track, mood);
            r.extra = Some(Radio::spawn(ctx, move |cancel| {
                radio::explore(&track, dial, query.as_deref(), cancel)
            }));
        }
        let cursor = r.cursor.clone();
        r.job = Some(Radio::spawn(ctx, move |cancel| {
            radio::fetch(&seed, cursor, cancel)
        }));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn video(id: usize, title: &str, artist: &str) -> Video {
        serde_json::from_value(serde_json::json!({"id":id.to_string(),"title":title,"artist":artist,"source":"YouTube","duration":"3:20"})).unwrap()
    }
    #[test]
    fn keeps_rank_diversity_vietnamese_and_original_selection() {
        let first = video(0, "Một ngày", "Chillies");
        let mut list = vec![first.clone()];
        let mut page = Page::default();
        for i in 1..=18 {
            page.native.push(video(
                i,
                &format!("Bài hát {i}"),
                if i <= 8 {
                    "Chillies"
                } else {
                    [
                        "Vũ",
                        "Tóc Tiên",
                        "Hà Anh",
                        "Hiền Hồ",
                        "Phương Ly",
                        "Trúc Nhân",
                    ][i % 6]
                },
            ));
        }
        page.native.extend([
            first,
            video(90, "Bài hát 1", "Kênh khác"),
            video(91, "Perfect", "Ed Sheeran"),
        ]);
        page.explore.push(video(92, "Hello", "Adele"));
        let mut radio = Radio::default();
        radio.integrate(&mut list, 0, page);
        radio.rerank(&mut list, 0, 40, &[], None, &Default::default());
        assert_eq!(list.len(), 19);
        assert_eq!(list[0].id, "0");
        assert!(list.iter().all(Video::is_vpop));
        assert_eq!(list[1].id, "9");
        assert!(
            list[1..9]
                .iter()
                .map(|v| &v.artist)
                .collect::<HashSet<_>>()
                .len()
                >= 5
        );
    }
    #[test]
    fn pc_ranking_preserves_pinned_and_manual_order() {
        let seed = video(0, "Một ngày", "Chillies");
        let pinned = video(1, "Yellow", "Coldplay");
        let mut download = Download::default();
        download.sequence = vec![
            seed.clone(),
            pinned.clone(),
            video(2, "Trailer hậu trường", "Chillies"),
            video(3, "Mưa thu", "Vũ"),
        ];
        download.priority.push(pinned.url());
        let current = Preview::fixture(seed);
        let ctx = egui::Context::default();
        let mut prefs = Preferences::default();
        prefs.autoplay = true;
        let update = |d: &mut Download| {
            d.radio.invalidate();
            d.radio.empty = 2; // Offline, no background page.
            d.update_radio(
                &ctx,
                Some(&current),
                &prefs,
                &[],
                &Default::default(),
                Some(Mood::Upbeat),
                true,
            );
        };
        download.order = super::super::Order::Results;
        update(&mut download);
        let ids = |d: &Download| d.sequence.iter().map(|s| s.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&download), ["0", "1", "2", "3"]);
        download.order = super::super::Order::Auto;
        update(&mut download);
        assert_eq!(ids(&download), ["0", "1", "3"]);
    }
    #[test]
    fn dial_changes_rank_and_clear_cancels_both_workers() {
        let history = vec![video(4, "Other", "Known")];
        let mut list = vec![
            video(0, "Song", "Seed"),
            video(1, "Familiar", "Known"),
            video(2, "New", "Unknown"),
        ];
        let mut radio = Radio::default();
        radio.rerank(&mut list, 0, 0, &history, None, &Default::default());
        assert_eq!(list[1].id, "1");
        radio.rerank(&mut list, 0, 100, &history, None, &Default::default());
        assert_eq!(list[1].id, "2");
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        radio.job = Some(Job {
            cancel: cancel.clone(),
            rx,
        });
        let (tx2, rx) = mpsc::channel();
        radio.extra = Some(Job {
            cancel: cancel.clone(),
            rx,
        });
        radio.clear();
        assert!(radio.cleared && cancel.load(Ordering::Relaxed));
        assert!(tx.send(Page::default()).is_err() && tx2.send(Page::default()).is_err());
    }

    #[test]
    #[ignore = "public Vietnamese radio pages"]
    fn vietnamese_radio_queue() {
        let mut seed = video(0, "Nơi này có anh", "Sơn Tùng M-TP");
        seed.id = "FN7ALfpGxiI".to_owned();
        let mut list = vec![seed.clone()];
        let mut r = Radio::default();
        let cancel = AtomicBool::new(false);
        for page in 1..=2 {
            let before = list.len();
            let data = radio::fetch(&seed, r.cursor.clone(), &cancel);
            r.integrate(&mut list, 0, data);
            r.rerank(&mut list, 0, 40, &[], None, &Default::default());
            let n = list[1..]
                .iter()
                .take(8)
                .map(|v| identity(v).1)
                .collect::<HashSet<_>>()
                .len();
            println!(
                "VN page {page}: {} new, top 8 artists={n}",
                list.len() - before
            );
            assert!(list.len() > before && n >= 5);
            assert!(list.iter().all(|v| v.is_vpop() && v.short_song()));
            assert_eq!(
                list.iter().map(|v| &v.id).collect::<HashSet<_>>().len(),
                list.len()
            );
        }
    }
}
