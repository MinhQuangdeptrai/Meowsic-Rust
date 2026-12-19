use super::*;
use crate::library::Library;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Instant;
pub(super) mod discovery;
struct Selection {
    rows: Vec<Video>,
    complete: bool,
}
#[derive(Default)]
pub struct Home {
    profile: Arc<crate::recommendations::Profile>,
    mood: Option<crate::mood::Mood>,
    dial: u8,
    pub featured: usize,
    pub rows: Vec<Video>,
    pub recent: Vec<Video>,
    covers: covers::Covers,
    replay_covers: covers::Covers,
    pending: Option<mpsc::Receiver<Selection>>,
    cancel: Arc<AtomicBool>,
    round: usize,
    initialized: bool,
    pub status: String,
    genre: String,
    current: String,
    heard: Duration,
    last: Option<Instant>,
    credited: bool,
}
impl Home {
    pub fn profile_changed(&self, profile: &Arc<crate::recommendations::Profile>) -> bool {
        !Arc::ptr_eq(&self.profile, profile)
    }
    pub fn credited(&self) -> bool {
        self.credited
    }
    pub fn invalidate(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.pending = None;
        self.initialized = false;
    }
    pub fn personalize(
        &mut self,
        profile: &Arc<crate::recommendations::Profile>,
        mood: Option<crate::mood::Mood>,
        dial: u8,
    ) {
        self.profile = profile.clone();
        self.mood = mood;
        self.dial = dial;
    }
    pub fn restore(db: &Library) -> Self {
        Self {
            dial: 40,
            rows: discovery::mix(
                vec![db.online_data("home-songs").unwrap_or_default()],
                &[],
                &[],
            ),
            recent: db.online_data("online-recent").unwrap_or_default(),
            ..Default::default()
        }
    }
    pub fn tick(&mut self, v: Option<&Video>, playing: bool, learn: bool, db: &Library) {
        let Some(v) = v else {
            self.last = None;
            return;
        };
        let key = v.url();
        if self.current != key {
            self.current = key;
            self.heard = Duration::ZERO;
            self.last = None;
            self.credited = false;
        }
        let now = Instant::now();
        if playing && let Some(last) = self.last {
            self.heard += (now - last).min(Duration::from_secs(1));
        }
        self.last = if playing { Some(now) } else { None };
        if learn && !self.credited && self.heard >= Duration::from_secs(20) {
            self.credited = true;
            self.recent.retain(|old| old.url() != v.url());
            self.recent.insert(0, v.clone());
            self.recent.truncate(24);
            self.replay_covers = Default::default();
            if let Err(e) = db.save_online("online-recent", &self.recent) {
                self.status = e.to_string();
            }
        }
    }
    pub fn update(&mut self, ctx: &egui::Context, db: &Library, genre: &str, learn: bool) {
        if learn && !self.recent.is_empty() {
            if self.replay_covers.images.is_empty() {
                self.replay_covers =
                    covers::Covers::start(ctx, &self.recent[..self.recent.len().min(4)]);
            }
            self.replay_covers.poll();
        }
        if !self.initialized {
            self.initialized = true;
            self.rows.retain(Video::short_song);
            self.refresh(ctx, genre, learn);
        } else if genre != self.genre {
            self.refresh(ctx, genre, learn);
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Selection { rows, complete }) => {
                    if complete {
                        self.pending = None;
                    }
                    if rows.is_empty() {
                        if complete {
                            self.status = "Chưa lấy được bài mới. Bạn có thể thử lại.".into();
                        }
                    } else {
                        let keep = self
                            .rows
                            .iter()
                            .map(Video::url)
                            .eq(rows.iter().take(self.rows.len()).map(Video::url));
                        if keep {
                            self.covers.append_home(ctx, &rows[self.rows.len()..]);
                        } else {
                            self.featured = 0;
                            self.covers = covers::Covers::sized(ctx, &rows, 960);
                        }
                        self.rows = rows;
                        self.status.clear();
                        if complete && let Err(e) = db.save_online("home-songs", &self.rows) {
                            self.status = e.to_string();
                        }
                    }
                    ctx.request_repaint();
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.status = "Không tải được gợi ý. Hãy thử lại.".into();
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        self.covers.poll();
    }
    pub fn refresh(&mut self, ctx: &egui::Context, genre: &str, learn: bool) {
        self.genre = genre.into();
        let history = if learn {
            self.recent.clone()
        } else {
            Vec::new()
        };
        let vietnamese = discovery::vietnamese_session(genre, &history)
            || (self.mood.is_some_and(|m| m.mixes()[0] == genre)
                && history.first().is_some_and(Video::is_vpop));
        // A cached mix can predate the current genre. Keep covers and indices
        // aligned while the new recommendations are still being fetched.
        let old_len = self.rows.len();
        if vietnamese {
            self.rows.retain(Video::is_vpop);
        }
        if old_len != self.rows.len() || self.covers.images.len() != self.rows.len() {
            self.featured = 0;
            self.covers = covers::Covers::sized(ctx, &self.rows, 960);
        }
        let shown = self.rows.clone();
        let mut queries = discovery::queries(genre, &history, self.round);
        let profile = self.profile.clone();
        let mood = self.mood;
        let dial = self.dial;
        if genre == "Tất cả" || genre == "V-Pop" || mood.is_some_and(|m| m.mixes()[0] == genre)
        {
            let mut personalized = profile.queries(self.round, mood);
            if vietnamese {
                for q in &mut personalized {
                    if !q.to_lowercase().contains("việt") {
                        q.push_str(" Việt");
                    }
                }
            }
            personalized.extend(queries);
            let mut seen = std::collections::HashSet::new();
            personalized.retain(|q| seen.insert(crate::lyrics::key(q)));
            queries = personalized;
            queries.truncate(6);
        }
        self.round = self.round.wrapping_add(1);
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.status = "Đang chọn bài cho bạn…".into();
        let radio_seed = history
            .first()
            .filter(|v| {
                v.source == Source::YouTube
                    && v.id.len() == 11
                    && (genre == "Tất cả" || (genre == "V-Pop" && v.is_vpop()))
            })
            .map(|v| v.id.clone());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut related = std::collections::HashSet::new();
            let mut groups = std::thread::scope(|s| {
                let first = radio_seed.map(|id| s.spawn(move || radio::youtube(&id, None).0));
                let mut groups = discovery::collect_groups(&queries, &cancel);
                if let Some(Ok(rows)) = first.map(|job| job.join()) {
                    related.extend(rows.iter().map(Video::url));
                    groups.insert(0, rows);
                }
                groups
            });
            if vietnamese {
                for group in &mut groups {
                    group.retain(|v| {
                        v.is_vpop() && !v.title.to_lowercase().contains("nhạc hoa lời việt")
                    });
                }
            }
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let candidates =
                discovery::personalized(groups, &history, &shown, &profile, &related, mood, dial);
            let mut rows = Vec::new();
            // Make the first shelf interactive while the remaining songs are checked.
            for batch in candidates.chunks(8).take(3) {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                rows.extend(discovery::verify(batch, &cancel));
                if rows.len() >= discovery::LIMIT {
                    break;
                }
                if !rows.is_empty() && rows.len() < candidates.len() {
                    if tx
                        .send(Selection {
                            rows: rows.clone(),
                            complete: false,
                        })
                        .is_err()
                    {
                        return;
                    }
                    ctx.request_repaint();
                }
            }
            rows.truncate(discovery::LIMIT);
            let _ = tx.send(Selection {
                rows,
                complete: true,
            });
            ctx.request_repaint();
        });
    }
    pub fn loading(&self) -> bool {
        self.pending.is_some()
    }
    pub fn replay_image(&self, i: usize) -> Option<&egui::TextureHandle> {
        self.replay_covers.images.get(i)?.as_ref()
    }
    pub fn tint(&self) -> Option<egui::Color32> {
        self.covers.tints.get(self.featured).copied().flatten()
    }
    pub fn image(&self, i: usize) -> Option<&egui::TextureHandle> {
        self.covers.images.get(i)?.as_ref()
    }
}
#[test]
fn cache_and_duration_rules() {
    let db = Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let mut v = Video {
        id: "test".into(),
        title: "Song".into(),
        artist: "Artist".into(),
        duration: "5:59".into(),
        source: Source::YouTube,
        cover: Default::default(),
        thumbnail: None,
    };
    assert!(v.short_song());
    for d in ["6:00", "1:02:00", "", "live", "4:99"] {
        v.duration = d.into();
        assert!(!v.short_song());
    }
    v.duration = "3:40".into();
    db.save_online("online-recent", &vec![v.clone()]).unwrap();
    db.save_online("home-songs", &vec![v.clone()]).unwrap();
    let restored = Home::restore(&db);
    assert_eq!(restored.rows[0].id, v.id);
    assert_eq!(restored.recent[0].artist, "Artist");
    let mut long = v.clone();
    long.id = "long".into();
    long.duration = "35:05".into();
    assert_eq!(ordered(&v, &[v.clone(), long]).len(), 1);
}
#[test]
#[ignore = "requires public recommendation search and player checks"]
fn home_probe() {
    let ctx = egui::Context::default();
    let db = Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    db.save_online(
        "online-recent",
        &vec![Video {
            id: "heard".into(),
            title: "Đại Lộ Mặt Trời".into(),
            artist: "Chillies".into(),
            duration: "4:32".into(),
            source: Source::YouTube,
            cover: Default::default(),
            thumbnail: None,
        }],
    )
    .unwrap();
    let mut home = Home::restore(&db);
    let app = crate::Meowsic::from_library(&ctx, db).unwrap();
    home.personalize(&app.reco.profile, None, 40);
    let db = app.db;
    home.update(&ctx, &db, "Tất cả", true);
    let start = Instant::now();
    while home.pending.is_some() {
        std::thread::sleep(Duration::from_millis(100));
        home.update(&ctx, &db, "Tất cả", true);
        assert!(start.elapsed().as_secs() < 110, "{}", home.status);
    }
    assert!(home.rows.len() >= 8, "{}", home.status);
    assert!(home.rows.iter().all(Video::short_song));
    assert!(home.rows.iter().all(Video::is_vpop));
    let artists = home
        .rows
        .iter()
        .map(|v| crate::lyrics::key(crate::lyrics::song_query(&v.title, &v.artist).1))
        .collect::<std::collections::HashSet<_>>();
    println!(
        "After a single Chillies song: {} songs, {} artists/channels",
        home.rows.len(),
        artists.len()
    );
    assert_eq!(artists.len(), home.rows.len());
    assert!(
        home.rows
            .iter()
            .all(|v| !crate::lyrics::key(&v.title).contains("dailomattroi"))
    );
    let saved: Vec<Video> = db.online_data("home-songs").unwrap();
    assert_eq!(saved.len(), home.rows.len());
    use eframe::App;
    let mut app = crate::Meowsic::from_library(&ctx, db).unwrap();
    app.smoke = false;
    app.volume = 0.;
    let mut frame = eframe::Frame::_new_kittest();
    let title = "Phát ngay";
    let draw = |app: &mut crate::Meowsic, events| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1380., 960.),
                )),
                events,
                ..Default::default()
            },
            |ctx| app.update(ctx, &mut frame),
        )
    };
    let mut draw = draw;
    let output = draw(&mut app, vec![]);
    let point = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == title => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("real song card should appear on the home screen");
    for pressed in [true, false] {
        draw(
            &mut app,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    assert!(
        app.download.preview_pending(),
        "home card should start playback directly"
    );
    while app.download.busy() {
        std::thread::sleep(Duration::from_millis(40));
        draw(&mut app, vec![]);
        assert!(start.elapsed().as_secs() < 100);
    }
    assert!(app.error.is_empty(), "{}", app.error);
    assert!(app.preview.is_some());
    assert!(app.audio.duration.unwrap().as_secs() < 360);
    let current = app.preview.as_ref().unwrap();
    for _ in 0..3 {
        assert!(app.download.shuffle_next(Some(current)));
        let (queue, at) = app.download.queue(Some(current)).unwrap();
        assert_eq!(at, 0);
        assert!(queue.len() >= 8 && queue.iter().all(Video::is_vpop));
        assert!(app.download.neighbour(current, 1, false).unwrap().is_vpop());
    }
    let expected = app.download.neighbour(current, 1, false).unwrap();
    let first = current.label.clone();
    let end = app.audio.duration.unwrap();
    app.audio
        .player
        .as_ref()
        .unwrap()
        .try_seek(end - Duration::from_secs(1))
        .unwrap();
    let transition = Instant::now();
    while app
        .preview
        .as_ref()
        .and_then(|p| p.video.as_ref())
        .is_none_or(|v| v.id != expected.id)
    {
        std::thread::sleep(Duration::from_millis(40));
        draw(&mut app, vec![]);
        assert!(app.error.is_empty(), "{}", app.error);
        assert!(
            transition.elapsed() < Duration::from_secs(40),
            "No automatic transition"
        );
    }
    println!(
        "After three shuffles, autoplay: {first} -> {}",
        expected.title
    );
    println!("Cached startup cards and direct playback OK");
    for v in &home.rows {
        println!("{} · {} · {}", v.title, v.artist, v.duration);
    }
}
