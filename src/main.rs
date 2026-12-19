#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod artwork;
mod audio;
mod backdrop;
mod direct;
mod eq;
mod icons;
mod island;
mod library;
mod loudness;
mod lyrics;
mod media;
mod metadata;
mod mood;
mod online;
mod overlay;
mod preferences;
mod recommendations;
mod smoke;
mod theme;
mod ui;
mod video;
mod vpop;
mod youtube;
use audio::Audio;
use eframe::egui;
use library::Library;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
const FORMATS: &[&str] = &["wav", "mp3", "m4a", "flac", "ogg"];
fn supported(p: &Path) -> bool {
    p.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| FORMATS.iter().any(|e| e.eq_ignore_ascii_case(s)))
}
fn title(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn clock(s: u64) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}
#[derive(Clone, Copy, PartialEq)]
enum View {
    Library,
    Playlists,
    Settings,
    Youtube,
    History,
    Picks,
    Favourites,
    Queue,
    Playlist(i64),
}
// Keep the playing list unchanged until a requested stream has actually opened.
struct PendingSong {
    id: usize,
    queue: Option<(View, Vec<usize>)>,
}
fn enqueue_next(queue: &mut Vec<usize>, current: Option<usize>, id: usize) {
    if current == Some(id) {
        return;
    }
    queue.retain(|&v| v != id);
    let at = queue
        .iter()
        .position(|&i| Some(i) == current)
        .map_or(0, |i| i + 1);
    queue.insert(at, id);
}
#[test]
fn queue_next_moves_without_duplicates() {
    let mut q = vec![0, 1, 2, 3];
    enqueue_next(&mut q, Some(1), 0);
    assert_eq!(q, [1, 0, 2, 3]);
    enqueue_next(&mut q, Some(1), 1);
    assert_eq!(q, [1, 0, 2, 3]);
}
#[derive(Clone, Copy, PartialEq, Default)]
enum Repeat {
    #[default]
    Off,
    All,
    One,
}
fn next_id(queue: &[usize], current: Option<usize>, repeat: Repeat, ended: bool) -> Option<usize> {
    let id = current?;
    if ended && repeat == Repeat::One {
        return Some(id);
    }
    let index = queue.iter().position(|&i| i == id)?;
    queue
        .get(index + 1)
        .or_else(|| queue.first().filter(|_| repeat == Repeat::All))
        .copied()
}
fn shuffle(queue: &mut [usize], current: Option<usize>) {
    use std::hash::{BuildHasher, RandomState};
    let random = RandomState::new();
    queue.sort_by_cached_key(|&id| (Some(id) != current, random.hash_one(id)));
}
#[test]
fn repeat_and_shuffle() {
    let mut q = vec![0, 1, 2];
    assert_eq!(next_id(&q, Some(2), Repeat::Off, true), None);
    assert_eq!(next_id(&q, Some(2), Repeat::All, true), Some(0));
    assert_eq!(next_id(&q, Some(1), Repeat::One, true), Some(1));
    assert_eq!(next_id(&q, Some(1), Repeat::One, false), Some(2));
    shuffle(&mut q, Some(2));
    assert_eq!(q[0], 2);
    q.sort();
    assert_eq!(q, [0, 1, 2]);
}
struct Meowsic {
    gpu: String,
    smoke: bool,
    smoke_start: std::time::Instant,
    sample_dir: Option<tempfile::TempDir>,
    measure: bool,
    mode: theme::Mode,
    prefs: preferences::Preferences,
    backdrop: backdrop::Backdrop,
    pc: ui::Desktop,
    listener: mood::Listener,
    reco: recommendations::Engine,
    home: youtube::Home,
    db: Library,
    songs: Vec<(PathBuf, bool)>,
    saved: std::collections::HashMap<usize, youtube::Video>,
    queue_origin: View,
    audio: Audio,
    media: Option<media::Media>,
    effects_open: bool,
    effects: library::Effects,
    art: artwork::Artwork,
    context: egui::Context,
    lyrics: lyrics::Lyrics,
    current: Option<usize>,
    resume: Duration,
    repeat: Repeat,
    speed: f32,
    queue: Vec<usize>,
    volume: f32,
    query: String,
    view: View,
    playlists: Vec<(i64, String)>,
    history: Vec<usize>,
    metadata: metadata::Index,
    download: online::Download,
    preview: Option<online::Preview>,
    youtube: youtube::Search,
    picks: Vec<usize>,
    members: Vec<usize>,
    draft: String,
    error: String,
}
#[test]
fn local_vpop_suggestions_use_tags_and_filenames() {
    let db = Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let mut app = Meowsic::from_library(&egui::Context::default(), db).unwrap();
    app.songs = [
        "Chillies - Đại Lộ Mặt Trời.mp3",
        "Coldplay - Yellow.mp3",
        "Track 03.mp3",
    ]
    .map(|name| (PathBuf::from(name), false))
    .to_vec();
    app.metadata.rows.resize_with(3, Default::default);
    app.metadata.rows[2].genre = "V-Pop".into();
    assert_eq!(app.suggested_queue(0, &[0, 1, 2]), [0, 2]);
    assert_eq!(app.suggested_queue(2, &[2, 1, 0]), [2, 0]);
    assert_eq!(app.suggested_queue(1, &[1, 0, 2]), [1, 0, 2]);
}
impl Meowsic {
    fn local_vpop(&self, i: usize) -> bool {
        let info = &self.metadata.rows[i];
        let (name, artist) = self.song_name(i);
        crate::lyrics::key(&info.genre) == "vpop" || vpop::matches(&name, &artist)
    }

    // User playlists and the explicit "play next" order are left alone.
    fn suggested_queue(&self, first: usize, list: &[usize]) -> Vec<usize> {
        if self.local_vpop(first) {
            list.iter()
                .copied()
                .filter(|&i| self.local_vpop(i))
                .collect()
        } else {
            list.to_vec()
        }
    }
    fn from_library(ctx: &egui::Context, db: Library) -> rusqlite::Result<Self> {
        let songs = db.songs()?;
        let saved = db.videos()?;
        let session = db.session(&songs)?;
        let mut art = artwork::Artwork::default();
        let mut lyrics = lyrics::Lyrics::default();

        let mut audio = Audio::default();
        let effects = db.effects()?;
        audio.effects(effects.enabled, &effects.gains, effects.normalize);
        if let Some(i) = session.current {
            if let Some(video) = saved.get(&i) {
                art.online(video, ctx);
                lyrics.restore(&video.url(), &db);
            } else {
                art.request(&songs[i].0, ctx);
                lyrics.load(&songs[i].0, &db);
            }
            if session.duration_ms > 0 {
                audio.duration = Some(Duration::from_millis(session.duration_ms));
            }
        }
        let mode = db.appearance()?;
        let prefs = db.options()?;
        audio.preferred = prefs.output.clone();
        theme::install_fonts(ctx, &prefs);
        theme::apply(ctx, mode);
        let metadata = metadata::Index::new(ctx.clone(), &songs);
        let history = db.history()?;
        let mut app = Self {
            reco: recommendations::Engine::restore(&db, prefs.learn_mood),
            pc: Default::default(),
            home: youtube::Home::restore(&db),
            listener: Default::default(),
            backdrop: Default::default(),
            gpu: String::new(),
            smoke: false,
            smoke_start: std::time::Instant::now(),
            sample_dir: None,
            measure: false,
            mode,
            playlists: db.playlists()?,
            history,
            metadata,
            download: Default::default(),
            preview: None,
            youtube: Default::default(),
            picks: Vec::new(),
            db,
            songs,
            saved,
            queue_origin: View::Queue,
            audio,
            media: None,
            effects,
            effects_open: false,
            art,
            context: ctx.clone(),
            lyrics,
            current: session.current,
            resume: Duration::from_millis(session.position_ms),
            queue: session.queue,
            speed: preferences::RATES[prefs.speed],
            prefs,
            repeat: Repeat::Off,
            volume: session.volume,
            query: String::new(),
            view: View::Picks,
            members: vec![],
            draft: String::new(),
            error: String::new(),
        };
        app.refresh_picks();
        Ok(app)
    }

    fn import(&mut self, mut paths: Vec<PathBuf>) {
        paths.retain(|p| supported(p) && p.is_file());
        if paths.is_empty() {
            self.error = "Chọn tệp MP3, WAV, FLAC, M4A hoặc OGG.".into();
            return;
        }
        match self.db.import(&paths).and_then(|_| self.db.songs()) {
            Ok(songs) => {
                self.songs = songs;
                self.metadata.extend(&self.songs);
                self.pc.reset_filter();
                self.view = View::Library;
                self.query.clear();
                self.error.clear();
            }
            Err(e) => self.error = e.to_string(),
        }
    }
    fn record_song(&mut self, id: usize) {
        self.reco.dirty = true;
        match self.db.record_play(self.songs[id].0.to_str().unwrap()) {
            Ok(()) => {
                self.history.retain(|&i| i != id);
                self.history.insert(0, id);
                self.history.truncate(200);
            }
            Err(e) => self.error = e.to_string(),
        }
    }
    fn play(&mut self, id: usize) -> bool {
        if let Some(video) = self.saved.get(&id) {
            if self.download.saving() {
                self.error = "Chờ tải tệp xong rồi phát lại bài này.".into();
                return false;
            }
            self.download
                .play_result(self.context.clone(), video.clone());
            self.download.saved_song = Some(PendingSong { id, queue: None });
            return true;
        }
        self.download.cancel_preview();
        let start = if Some(id) == self.current {
            self.resume
        } else {
            Duration::ZERO
        };
        match self
            .audio
            .load(&self.songs[id].0, self.volume, start, self.speed)
        {
            Ok(()) => {
                if self.preview.is_some() {
                    self.download.leave_radio();
                }
                self.preview = None;
                self.resume = Duration::ZERO;
                self.current = Some(id);
                self.track_started(None);
                if self.prefs.learn_mood {
                    self.listener
                        .start(mood::local(&self.songs[id].0, self.metadata.rows.get(id)));
                }
                self.art.request(&self.songs[id].0, &self.context);
                self.lyrics.load(&self.songs[id].0, &self.db);
                self.error.clear();
                self.record_song(id);
                true
            }
            Err(e) => {
                self.error = format!("{}: {e}", title(&self.songs[id].0));
                false
            }
        }
    }
    fn online_step(&mut self, offset: isize) -> bool {
        if self.download.saving() {
            return false;
        }
        if let Some(track) = &self.preview
            && let Some(video) = self
                .download
                .neighbour(track, offset, self.repeat == Repeat::All)
        {
            self.error.clear();
            self.download.play_result(self.context.clone(), video);
            if offset == 1 {
                self.download.action = online::Action::Skip;
            }
            return true;
        }
        false
    }
    fn step(&mut self, offset: isize) {
        if self.current.is_none() && self.preview.is_some() {
            self.online_step(offset);
            return;
        }
        if offset == 1 {
            if let Some(id) = next_id(&self.queue, self.current, self.repeat, false) {
                self.play(id);
            }
            return;
        }
        if let Some(i) = self
            .queue
            .iter()
            .position(|&id| Some(id) == self.current)
            .and_then(|i| i.checked_add_signed(offset))
            .and_then(|i| self.queue.get(i))
            .copied()
        {
            self.play(i);
        }
    }
    fn toggle(&mut self, visible: &[usize]) {
        if let Some(p) = &self.audio.player {
            if p.is_paused() { p.play() } else { p.pause() }
        } else if self.download.preview_pending() {
            return;
        } else if self.current.is_none() && self.preview.is_some() {
            // Retry the displayed song after a failed or cancelled automatic transition.
            self.online_step(0);
        } else if let Some(&id) = self
            .current
            .or_else(|| self.queue.first().copied())
            .or_else(|| visible.first().copied())
            .as_ref()
        {
            if self.queue.contains(&id) {
                self.play(id);
            } else {
                self.start_list(id, visible);
            }
        }
    }
}
impl eframe::App for Meowsic {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn on_exit(&mut self) {
        self.reco.finish(&self.db, false, false);
        if self.effects_open {
            if let Err(e) = self.db.save_effects(self.effects) {
                eprintln!("Không lưu được EQ: {e}");
            }
        }
        let position = self.audio.player.as_ref().map_or(self.resume, |p| {
            if p.empty() {
                Duration::ZERO
            } else {
                p.get_pos().mul_f32(self.speed)
            }
        });
        let s = library::Session {
            queue: std::mem::take(&mut self.queue),
            current: self.current,
            position_ms: if self.preview.is_some() {
                0
            } else {
                position.as_millis() as u64
            },
            duration_ms: self.audio.duration.unwrap_or_default().as_millis() as u64,
            volume: self.volume,
        };
        if let Err(e) = self.db.save_session(&self.songs, &s) {
            eprintln!("Không lưu được phiên nghe: {e}");
        }
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Err(e) = self
            .audio
            .refresh_output(&self.prefs.output, self.view == View::Settings)
        {
            self.error = format!("Đầu ra âm thanh · {e}");
        }
        if self.audio.player.is_some() || self.view == View::Settings {
            ctx.request_repaint_after(Duration::from_secs(2));
        }
        if let Some(end) = self.pc.sleep {
            let remaining = end.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                if let Some(p) = &self.audio.player {
                    p.pause();
                }
                self.pc.sleep = None;
            } else {
                ctx.request_repaint_after(remaining.min(Duration::from_secs(1)));
            }
        }
        if self.prefs.learn_mood
            && self.listener.tick(
                self.audio
                    .player
                    .as_ref()
                    .is_some_and(|p| !p.empty() && !p.is_paused() && !p.buffering()),
                self.audio.duration,
            )
            && self.view == View::Picks
        {
            self.refresh_picks();
        }
        self.reco.tick(
            self.audio
                .player
                .as_ref()
                .is_some_and(|p| !p.empty() && !p.is_paused() && !p.buffering()),
        );
        let before_credit = self.home.credited();
        self.home.tick(
            self.preview
                .as_ref()
                .filter(|p| !p.is_clip())
                .and_then(|p| p.video.as_ref()),
            self.audio
                .player
                .as_ref()
                .is_some_and(|p| !p.is_paused() && !p.empty() && !p.buffering()),
            self.prefs.learn_mood,
            &self.db,
        );
        if !before_credit && self.home.credited() {
            self.reco.dirty = true;
        }
        self.art.update(ctx);
        self.download.economical = self.prefs.data_saver || self.prefs.quality == 2;
        if self.prefs.learn_mood
            && self.preview.as_ref().is_some_and(|p| !p.is_clip())
            && let Some(player) = &self.audio.player
        {
            self.download.radio.taste.tick(
                &self.db,
                !player.is_paused()
                    && !player.empty()
                    && !player.buffering()
                    && !self.download.busy(),
                player.get_pos().mul_f32(self.speed),
                self.speed,
            );
        }
        let before = self.prefs.clone();
        let old_effects = self.effects;
        if self.effects_open {
            let before = self.effects;
            egui::Window::new("Bộ chỉnh âm")
                .open(&mut self.effects_open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.checkbox(&mut self.effects.enabled, "EQ 10 dải");
                    ui.horizontal(|ui| {
                        for (hz, gain) in eq::BANDS.iter().zip(&mut self.effects.gains) {
                            ui.vertical(|ui| {
                                ui.set_width(44.);
                                ui.label(if *hz >= 1000. {
                                    format!("{}k", hz / 1000.)
                                } else {
                                    format!("{hz:.0}")
                                });
                                ui.add(
                                    egui::Slider::new(gain, -eq::MAX_DB..=eq::MAX_DB)
                                        .vertical()
                                        .step_by(0.5)
                                        .show_value(false),
                                );
                                ui.label(format!("{gain:+.1}"));
                            });
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Đặt lại EQ").clicked() {
                            self.effects.gains = [0.; 10];
                        }
                        ui.weak("Hz · ±12 dB");
                    });
                    ui.checkbox(&mut self.effects.normalize, "Cân bằng âm lượng");
                });
            if self.effects != before {
                self.audio.effects(
                    self.effects.enabled,
                    &self.effects.gains,
                    self.effects.normalize,
                );
            }
            if !self.effects_open {
                if let Err(e) = self.db.save_effects(self.effects) {
                    self.error = e.to_string();
                }
            }
        }
        if let Some(result) = self.download.poll() {
            let requested = self.download.saved_song.take();
            match result {
                Ok(online::ResultFile::Saved(path)) => self.import(vec![path]),
                Ok(online::ResultFile::Temporary(track)) => {
                    match self.audio.online(&track, self.volume, self.speed) {
                        Ok(()) => {
                            self.current = requested.as_ref().map(|s| s.id);
                            if let Some(song) = requested {
                                self.download.leave_radio();
                                if let Some((origin, queue)) = song.queue {
                                    self.queue_origin = origin;
                                    self.queue = queue;
                                }
                            }
                            self.resume = Duration::ZERO;
                            self.lyrics = Default::default();
                            let clip = track.is_clip();
                            if clip {
                                self.reco.finish(&self.db, false, false);
                                self.listener.finish();
                            } else {
                                self.track_started(track.video.as_ref());
                            }
                            if let Some(video) = &track.video {
                                self.download.radio.started(
                                    video,
                                    self.download.action,
                                    &self.db,
                                    self.audio.duration,
                                    self.prefs.learn_mood && !clip,
                                );
                                self.lyrics.restore(&video.url(), &self.db);
                                self.art.online(video, ctx);
                            } else {
                                self.art = Default::default();
                            }
                            if self.prefs.learn_mood && !clip {
                                self.listener.start(mood::classify(&track.label));
                            }
                            self.preview = Some(track);
                            self.error.clear();
                            if !clip && let Some(i) = self.current {
                                self.record_song(i);
                            }
                        }
                        Err(e) => self.error = e.to_string(),
                    }
                }
                Err(e) => {
                    if !(requested.is_none()
                        && self.current.is_none()
                        && self.prefs.autoplay
                        && self.repeat == Repeat::Off
                        && self.audio.player.is_none()
                        && self.download.retry_radio(ctx, self.preview.as_ref()))
                    {
                        self.error = e;
                    }
                }
            }
        }
        if self.metadata.poll() {
            self.reco.dirty = true;
            if self.view == View::Picks {
                self.refresh_picks();
            }
        }
        let drops = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect::<Vec<_>>()
        });
        if !drops.is_empty() {
            self.import(drops)
        }
        let radio_enabled = self.current.is_none()
            && self.repeat == Repeat::Off
            && self.audio.player.is_some()
            && (self.download.station() || self.audio.duration.is_none_or(|d| d.as_secs() < 360));
        self.sync_profile();
        self.download.update_radio(
            ctx,
            self.preview.as_ref(),
            &self.prefs,
            &self.home.recent,
            &self.reco.profile,
            self.listener.choice,
            radio_enabled,
        );
        let waiting = self
            .audio
            .player
            .as_ref()
            .is_some_and(|p| p.empty() && p.stream_error().is_none())
            && !self.download.busy()
            && self
                .download
                .queue(self.preview.as_ref())
                .is_some_and(|(rows, i)| i + 1 == rows.len())
            && self.download.radio.wait_for_page();
        if waiting {
            ctx.request_repaint_after(Duration::from_millis(120));
        } else if self.audio.player.as_ref().is_some_and(|p| p.empty()) {
            let failed = self
                .audio
                .player
                .as_ref()
                .and_then(audio::Playback::stream_error);
            if failed.is_none() {
                self.reco.finish(&self.db, true, self.repeat == Repeat::One);
            } else {
                self.reco.discard();
            }
            let switching = failed.is_none()
                && self.current.is_none()
                && !self.download.busy()
                && self.preview.is_some()
                && (self.prefs.autoplay
                    || self.download.user_order()
                    || self.repeat != Repeat::Off)
                && self.online_step(if self.repeat == Repeat::One { 0 } else { 1 });
            if switching {
                self.download.action = if self.repeat == Repeat::One {
                    online::Action::Loop
                } else {
                    online::Action::Auto
                };
            }
            if let Some(error) = failed {
                self.error = error;
            }
            self.listener.finish();
            self.audio.player = None;
            if !switching && self.current.is_none() && self.preview.take().is_some() {
                self.download.radio = Default::default();
                self.lyrics = Default::default();
                self.pc.cinema = false;
                if ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                }
                self.art = Default::default();
                self.audio.duration = None;
            }
            if !self.download.preview_pending() {
                if let Some(id) = next_id(&self.queue, self.current, self.repeat, true) {
                    self.play(id);
                } else if self.prefs.autoplay
                    && !matches!(
                        self.queue_origin,
                        View::Playlist(_) | View::Favourites | View::Queue
                    )
                    && let Some(current) = self.current
                {
                    self.refresh_picks();
                    if let Some(&id) = self
                        .suggested_queue(current, &self.picks)
                        .iter()
                        .find(|i| **i != current && !self.queue.contains(i))
                    {
                        self.queue.push(id);
                        self.play(id);
                    }
                }
            }
        }
        if self.audio.player.as_ref().is_some_and(|p| !p.is_paused()) {
            ctx.request_repaint_after(Duration::from_millis(if self.prefs.saver {
                500
            } else {
                200
            }));
        }
        if !self.download.busy()
            && self.current.is_none()
            && self.prefs.autoplay
            && !self.download.economical
            && self.repeat != Repeat::One
            && let Some(track) = &self.preview
            && let Some(p) = &self.audio.player
            && !p.is_paused()
            && !p.buffering()
            && p.get_pos() >= Duration::from_secs(3)
        {
            let next = self
                .download
                .neighbour(track, 1, self.repeat == Repeat::All);
            self.download.prepare_next(ctx, next);
        } else if !self.prefs.autoplay || self.download.economical || self.preview.is_none() {
            self.download.stop_prefetch();
        }
        self.music_ui(ctx);
        if before != self.prefs {
            if before.learn_mood != self.prefs.learn_mood {
                self.download.radio.reset(&self.db);
                self.reco.reset(&self.db);
                self.home.invalidate();
                self.listener = Default::default();
                self.refresh_picks();
            }
            if before.font != self.prefs.font || before.weight != self.prefs.weight {
                theme::install_fonts(ctx, &self.prefs);
            }
            if before.saver != self.prefs.saver {
                self.backdrop.set(if self.prefs.saver {
                    theme::Mode::Dark
                } else {
                    self.mode
                });
            }
            if let Err(e) = self.db.save_options(&self.prefs) {
                self.error = e.to_string();
            }
            ctx.request_repaint();
        }
        if old_effects != self.effects && !self.effects_open {
            self.audio.effects(
                self.effects.enabled,
                &self.effects.gains,
                self.effects.normalize,
            );
            if let Err(e) = self.db.save_effects(self.effects) {
                self.error = e.to_string();
            }
        }
        if self.measure && ctx.cumulative_frame_nr() == 1 {
            println!("UI_READY");
        }
        if self.measure {
            println!("FRAME {}", ctx.cumulative_frame_nr());
        }
        if self.smoke && self.view == View::Youtube {
            let cinema = std::env::args_os().any(|a| a == "--cinema");
            let id = if cinema {
                "jNQXAC9IVRw"
            } else if std::env::args_os().any(|a| a == "--indie") {
                "NCQDC9e2j44"
            } else if std::env::args_os().any(|a| a == "--ricky") {
                "hSqkYC4BeKc"
            } else if std::env::args_os().any(|a| a == "--queue") {
                "FN7ALfpGxiI"
            } else {
                "psZ1g9fMfeo"
            };
            assert!(self.error.is_empty(), "{}", self.error);
            if self.preview.is_none()
                && !self.download.busy()
                && let Some(item) = self.youtube.smoke_track(id)
            {
                println!("Testing {} {}", item.id, item.title);
                if std::env::args_os().any(|a| a == "--queue") {
                    assert!(
                        item.short_song(),
                        "Radio needs a short song, got {}",
                        item.duration
                    );
                    self.download.play_list(ctx.clone(), item, &[]);
                } else {
                    self.download.play_result(ctx.clone(), item);
                }
            }
            if cinema && self.preview.is_some() && !self.pc.cinema && self.youtube.smoke_ready() {
                self.toggle_cinema();
                self.toggle_video();
            }
            if std::env::args_os().any(|a| a == "--queue")
                && !self.pc.showing_queue()
                && self.youtube.smoke_ready()
                && let Some((rows, _)) = self.download.queue(self.preview.as_ref())
                && rows.len() >= 6
            {
                println!("RADIO_READY {} tracks", rows.len());
                self.pc.show_queue();
                if std::env::args_os().any(|a| a == "--saved") {
                    self.prefs.lyrics = false;
                    self.toggle_cinema();
                }
                ctx.request_repaint();
                return;
            }
            if self.art.texture.is_none()
                || (std::env::args_os().any(|a| a == "--queue")
                    && self
                        .download
                        .queue(self.preview.as_ref())
                        .is_none_or(|(q, _)| q.len() < 6))
                || (cinema && !self.pc.smoke_video_ready())
                || !self.youtube.smoke_ready()
                || self
                    .audio
                    .player
                    .as_ref()
                    .is_none_or(|p| p.get_pos() < Duration::from_millis(1050))
            {
                assert!(
                    self.smoke_start.elapsed() < Duration::from_secs(72),
                    "Online playback test timeout, loading={}, cover={}, results={}",
                    self.download.busy(),
                    self.art.texture.is_some(),
                    self.youtube.smoke_ready()
                );
                ctx.request_repaint_after(Duration::from_millis(40));
                return;
            }
        }
        if self.smoke
            && std::env::args_os().any(|a| a == "--home")
            && (self.home.loading()
                || self.home.rows.is_empty()
                || (0..self.home.rows.len().min(12)).any(|i| self.home.image(i).is_none()))
            && self.smoke_start.elapsed() < Duration::from_secs(35)
        {
            ctx.request_repaint_after(Duration::from_millis(80));
            return;
        }
        if self.smoke
            && ctx.cumulative_frame_nr() >= 2
            && (self.sample_dir.is_none() || self.art.texture.is_some())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        if self.smoke && theme::capture(ctx, self.mode) {
            println!(
                "RENDER_OK {} mode={:?} glass={} elapsed={:?} duration={:?}",
                self.gpu,
                self.mode,
                self.backdrop.active,
                self.smoke_start.elapsed(),
                self.audio.duration
            );
            if let Some(t) = self.preview.as_ref().and_then(|p| p.stream.as_ref()) {
                println!(
                    "STREAM_READY bytes={} total={} position={:?}",
                    t.bytes(),
                    t.size,
                    self.audio.player.as_ref().map(|p| p.get_pos())
                );
                assert!(t.size < 1024 * 1024 || t.bytes() < t.size);
            }
            self.smoke = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if self.smoke {
            assert!(
                self.smoke_start.elapsed() < Duration::from_secs(78),
                "No screenshot returned"
            );
            ctx.request_repaint();
        }
    }
}
fn main() -> eframe::Result {
    let flag = |name: &str| std::env::args_os().any(|a| a == name);
    let smoke = flag("--smoke");
    if flag("--windows-island") {
        dynamic_rust::run();
        return Ok(());
    }
    let size = if smoke && flag("--tall") {
        [1340., 988.]
    } else if smoke && flag("--compact") {
        [800., 460.]
    } else {
        [1180., 760.]
    };
    let mut options = eframe::NativeOptions::default();
    options.renderer = eframe::Renderer::Wgpu;
    options.viewport = egui::ViewportBuilder::default()
        .with_transparent(true)
        .with_decorations(false)
        .with_icon(icons::window())
        .with_inner_size(size)
        .with_min_inner_size([800., 460.]);
    eframe::run_native(
        "Meowsic",
        options,
        Box::new(|cc| {
            let info = cc
                .wgpu_render_state
                .as_ref()
                .ok_or("Missing wgpu device")?
                .adapter
                .get_info();
            let mut db = Library::new(if smoke {
                rusqlite::Connection::open_in_memory()?
            } else {
                let dir = PathBuf::from(
                    std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA unavailable")?,
                )
                .join("Meowsic-Rust");
                std::fs::create_dir_all(&dir)?;
                rusqlite::Connection::open(dir.join("library.db"))?
            })?;
            let sample_dir = if smoke && flag("--sample") {
                let dir = tempfile::tempdir()?;
                smoke::populate(&mut db, dir.path())?;
                Some(dir)
            } else {
                None
            };
            if smoke {
                let mode = if flag("--glass") {
                    theme::Mode::Glass
                } else if flag("--light") || flag("--apple") {
                    theme::Mode::Light
                } else {
                    theme::Mode::Dark
                };
                db.set_appearance(mode)?;
            }
            let mut app = Meowsic::from_library(&cc.egui_ctx, db)?;
            app.backdrop = backdrop::Backdrop::new(cc, smoke && flag("--fallback"));
            app.backdrop.set(if app.prefs.saver {
                theme::Mode::Dark
            } else {
                app.mode
            });
            app.gpu = format!("{} · {:?}", info.name, info.backend);
            app.smoke = smoke;
            app.lyrics.open = sample_dir.is_some();
            app.sample_dir = sample_dir;
            app.measure = flag("--measure");
            if smoke {
                app.prefs.island = flag("--island");
                app.prefs.obs = flag("--obs");
                if flag("--cinema") {
                    app.pc.cinema = !flag("--search");
                    app.prefs.lyrics = !flag("--no-lyrics");
                }
                if flag("--settings") {
                    app.view = View::Settings;
                }
                if flag("--mood") {
                    app.listener.choice = Some(mood::Mood::Calm);
                    app.refresh_picks();
                }
                if flag("--search") {
                    app.pc.youtube_filter();
                    app.volume = 0.;
                    app.query = if flag("--indie") {
                        "indie chill cùng MCK"
                    } else if flag("--ricky") {
                        "INDIE CHILL RICKY GUITAR"
                    } else if flag("--cinema") {
                        "Me at the zoo jawed"
                    } else if flag("--queue") {
                        "Sơn Tùng M-TP Nơi này có anh"
                    } else {
                        "Sơn Tùng M-TP Chúng Ta Của Hiện Tại"
                    }
                    .into();
                    app.submit_search();
                }
                if flag("--queue") && !flag("--search") {
                    app.pc.show_queue();
                }
                if flag("--offline") {
                    app.view = View::Library;
                    app.pc.reset_filter();
                }
                if flag("--playlists") {
                    app.view = View::Playlists;
                }
                if flag("--profile") {
                    app.view = View::History;
                }
            }

            app.media = match media::Media::new(cc) {
                Ok(m) => {
                    if smoke {
                        println!("SMTC_ATTACHED");
                    }
                    Some(m)
                }
                Err(e) => {
                    eprintln!("Windows media unavailable: {e}");
                    None
                }
            };
            Ok(Box::new(app))
        }),
    )
}
#[test]
fn formats_and_times() {
    assert!(supported(Path::new("Đêm.MP3")));
    assert!(!supported(Path::new("test.mp3.exe")));
    assert_eq!(clock(125), "2:05");
}
