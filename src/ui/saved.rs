use super::*;
use crate::youtube::Video;
use std::collections::HashSet;

// Pin the track while the dialog is open. Radio can move on in the meantime.
#[derive(Clone)]
pub(super) enum Target {
    Song(usize),
    Web(Video),
}
pub(super) enum Editor {
    Pick(Target, HashSet<i64>),
    Create(Option<Target>),
    Rename(i64),
    Delete(i64),
}

impl Meowsic {
    pub(super) fn can_save(&self) -> bool {
        self.current.is_some() || self.preview.as_ref().is_some_and(|p| p.video.is_some())
    }
    pub(super) fn saved_id(&self, v: &Video) -> Option<usize> {
        self.saved
            .iter()
            .find(|(_, song)| song.source == v.source && song.id == v.id)
            .map(|(&i, _)| i)
    }
    fn current_target(&self) -> Option<Target> {
        self.current
            .map(Target::Song)
            .or_else(|| self.preview.as_ref()?.video.clone().map(Target::Web))
    }
    pub(super) fn remember_song(&mut self, target: &Target) -> rusqlite::Result<usize> {
        match target {
            Target::Song(i) => Ok(*i),
            Target::Web(v) => {
                let url = v.url();
                if let Some(i) = self.saved_id(v) {
                    return Ok(i);
                }
                self.db.save_video(v)?;
                self.songs = self.db.songs()?;
                self.metadata.extend(&self.songs);
                let i = self
                    .songs
                    .iter()
                    .position(|(p, _)| p.to_str() == Some(&url))
                    .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
                self.saved.insert(i, v.clone());
                Ok(i)
            }
        }
    }
    pub(super) fn like_current(&mut self) {
        if let Some(target) = self.current_target() {
            match self.remember_song(&target) {
                Ok(i) => self.like(i),
                Err(e) => self.notify(e.to_string()),
            }
        }
    }
    pub(super) fn save_buttons(&mut self, ui: &mut Ui, heart: Rect, plus: Rect) {
        if !self.can_save() {
            return;
        }
        let liked = self
            .current
            .or_else(|| self.saved_id(self.preview.as_ref()?.video.as_ref()?))
            .is_some_and(|i| self.songs[i].1);
        if tool(
            ui,
            heart,
            None,
            if liked { "♥" } else { "♡" },
            "Yêu thích (H)",
            liked,
        )
        .clicked()
        {
            self.like_current();
        }
        if tool(ui, plus, None, "+", "Thêm vào playlist", false).clicked()
            && let Some(target) = self.current_target()
        {
            self.choose_playlist(target);
        }
    }
    pub(super) fn notify(&mut self, message: String) {
        self.pc.notice = Some((Instant::now(), message));
        self.context.request_repaint();
    }
    pub(super) fn choose_playlist(&mut self, target: Target) {
        let target = match target {
            Target::Web(v) => self
                .saved_id(&v)
                .map(Target::Song)
                .unwrap_or(Target::Web(v)),
            song => song,
        };
        let lists = match &target {
            Target::Song(i) => match self.db.lists_for(self.songs[*i].0.to_str().unwrap()) {
                Ok(lists) => lists,
                Err(e) => return self.notify(e.to_string()),
            },
            Target::Web(_) => HashSet::new(),
        };
        self.open_editor(Editor::Pick(target, lists));
    }
    fn list_name(&self, id: i64) -> &str {
        self.playlists
            .iter()
            .find(|p| p.0 == id)
            .map_or("", |p| p.1.as_str())
    }
    pub(super) fn open_editor(&mut self, edit: Editor) {
        self.draft = match edit {
            Editor::Rename(id) => self.list_name(id).to_owned(),
            _ => String::new(),
        };
        self.pc.saved_error.clear();
        self.pc.editor = Some(edit);
    }
    pub(super) fn change_membership(&mut self, id: i64, i: usize, add: bool) {
        match self
            .db
            .membership(id, self.songs[i].0.to_str().unwrap(), add)
        {
            Ok(()) => {
                self.reco.dirty = true;
                self.pc.playlist_counts.remove(&id);
                self.pc.playlist_first.remove(&id);
                if self.view == View::Playlist(id) {
                    if add && !self.members.contains(&i) {
                        self.members.push(i);
                    }
                    if !add {
                        self.members.retain(|&v| v != i);
                    }
                }
                if self.queue_origin == View::Playlist(id) {
                    if add && !self.queue.contains(&i) {
                        self.queue.push(i);
                    }
                    if !add && self.current != Some(i) {
                        self.queue.retain(|&v| v != i);
                    }
                }
                let action = if add {
                    "Đã thêm vào"
                } else {
                    "Đã gỡ khỏi"
                };
                self.notify(format!("{action} {}", self.list_name(id)));
            }
            Err(e) => self.notify(e.to_string()),
        }
    }
    fn submit_editor(&mut self, editor: &Editor) -> rusqlite::Result<()> {
        self.reco.dirty = true;
        let name = self.draft.trim().to_owned();
        match editor {
            Editor::Create(target) => {
                let id = if let Some(song) = target {
                    let i = self.remember_song(song)?;
                    self.db
                        .create_with_song(&name, self.songs[i].0.to_str().unwrap())?
                } else {
                    self.db.create(&name)?
                };
                self.playlists.push((id, name.clone()));
                if target.is_some() {
                    self.notify(format!("Đã thêm vào {name}"));
                } else {
                    self.navigate(View::Playlist(id));
                }
            }
            Editor::Rename(id) => {
                self.db.rename_list(*id, &name)?;
                if let Some(row) = self.playlists.iter_mut().find(|p| p.0 == *id) {
                    row.1 = name;
                }
            }
            Editor::Delete(id) => {
                self.db.delete_list(*id)?;
                self.playlists.retain(|p| p.0 != *id);
                self.pc.playlist_counts.remove(id);
                self.pc.playlist_first.remove(id);
                if self.queue_origin == View::Playlist(*id) {
                    self.queue_origin = View::Queue;
                }
                self.members.clear();
                self.navigate(View::Playlists);
            }
            Editor::Pick(..) => unreachable!(),
        }
        Ok(())
    }
    pub(super) fn saved_dialog(&mut self, ctx: &egui::Context) {
        if let Some((start, msg)) = &self.pc.notice {
            if let Some(left) = Duration::from_secs(2).checked_sub(start.elapsed()) {
                egui::Area::new("saved-notice".into())
                    .order(egui::Order::Tooltip)
                    .interactable(false)
                    .anchor(Align2::CENTER_TOP, vec2(0., 52.))
                    .show(ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.label(msg);
                        });
                    });
                ctx.request_repaint_after(left);
            } else {
                self.pc.notice = None;
            }
        }
        let Some(editor) = self.pc.editor.take() else {
            return;
        };
        let mut done = false;
        let response = egui::Modal::new("playlist-editor".into()).show(ctx, |ui| {
            ui.set_width(330.);
            ui.spacing_mut().item_spacing.y = 10.;
            ui.spacing_mut().button_padding = vec2(12., 7.);
            ui.heading(match editor {
                Editor::Pick(..) => "Thêm vào playlist",
                Editor::Create(_) => "Tạo playlist mới",
                Editor::Rename(_) => "Đổi tên playlist",
                Editor::Delete(_) => "Xóa playlist?",
            });
            if let Editor::Pick(target, _) | Editor::Create(Some(target)) = &editor {
                let name = match target {
                    Target::Song(i) => self.song_name(*i).0,
                    Target::Web(v) => v.title.clone(),
                };
                ui.add(egui::Label::new(name).truncate());
            }
            if let Editor::Pick(target, lists) = &editor {
                if ui.button("+ Tạo playlist mới").clicked() {
                    self.open_editor(Editor::Create(Some(target.clone())));
                    done = true;
                }
                egui::ScrollArea::vertical()
                    .max_height(235.)
                    .show(ui, |ui| {
                        for n in 0..self.playlists.len() {
                            let (id, name) = &self.playlists[n];
                            let id = *id;
                            let added = lists.contains(&id);
                            let action = if added { "Gỡ khỏi" } else { "Thêm vào" };
                            if ui
                                .add_sized(
                                    [ui.available_width(), 34.],
                                    egui::Button::new(format!("{action} · {name}"))
                                        .truncate()
                                        .selected(added),
                                )
                                .clicked()
                            {
                                match self.remember_song(target) {
                                    Ok(i) => self.change_membership(id, i, !added),
                                    Err(e) => self.notify(e.to_string()),
                                }
                                done = true;
                                break;
                            }
                        }
                    });
                done |= ui.button("Đóng").clicked();
                return;
            }
            let deleting = matches!(editor, Editor::Delete(_));
            let mut enter = false;
            if let Editor::Delete(id) = editor {
                ui.label(format!(
                    "Xóa “{}” khỏi thư viện? Các bài hát và mục Yêu thích vẫn được giữ lại.",
                    self.list_name(id)
                ));
            } else {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.draft)
                        .char_limit(64)
                        .hint_text("Tên playlist")
                        .desired_width(330.),
                );
                enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if !field.has_focus() {
                    field.request_focus();
                }
            }
            ui.horizontal(|ui| {
                done = ui.button("Hủy").clicked();
                let enabled = deleting || !self.draft.trim().is_empty();
                let label = if deleting {
                    "Xóa playlist"
                } else if matches!(editor, Editor::Rename(_)) {
                    "Lưu"
                } else {
                    "Tạo playlist"
                };
                if (ui.add_enabled(enabled, egui::Button::new(label)).clicked() || enter)
                    && enabled
                    && !done
                {
                    match self.submit_editor(&editor) {
                        Ok(()) => done = true,
                        Err(e)
                            if e.sqlite_error_code()
                                == Some(rusqlite::ErrorCode::ConstraintViolation) =>
                        {
                            self.pc.saved_error =
                                "Tên playlist đã tồn tại. Hãy chọn tên khác.".into()
                        }
                        Err(e) => self.pc.saved_error = e.to_string(),
                    }
                }
            });
            if !self.pc.saved_error.is_empty() {
                ui.colored_label(C::LIGHT_RED, &self.pc.saved_error);
            }
        });
        if !done && !response.should_close() {
            self.pc.editor = Some(editor);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Library, online::Preview};
    use eframe::App;
    fn video(source: &str, id: &str) -> Video {
        serde_json::from_value(serde_json::json!({
            "id":id,"title":"Nơi này có anh","artist":"Sơn Tùng M-TP","source":source,"duration":"4:39"
        })).unwrap()
    }
    #[test]
    fn mixed_members_survive_restart_and_playlist_deletion() -> rusqlite::Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let open = || Library::new(rusqlite::Connection::open(dir.path().join("library.db"))?);
        let mut db = open()?;
        db.import(&["old.wav".into()])?;
        let id = db.create_with_song("Cũ", "old.wav")?;
        for v in [
            video("YouTube", "FN7ALfpGxiI"),
            video("SoundCloud", "artist/song"),
            video("TikTok", "@artist/video/123"),
        ] {
            db.save_video(&v)?;
            db.toggle(&v.url())?;
            db.membership(id, &v.url(), true)?;
            db.save_video(&v)?;
            db.membership(id, &v.url(), true)?;
        }
        assert!(db.create_with_song("Lỗi", "unknown").is_err());
        assert_eq!(db.playlists()?.len(), 1);
        db.rename_list(id, " Mưa ")?;
        drop(db);
        let ctx = egui::Context::default();
        let mut app = Meowsic::from_library(&ctx, open()?)?;
        assert_eq!(app.playlists, [(id, "Mưa".into())]);
        assert_eq!(app.db.members(id)?, [0, 1, 2, 3]);
        assert_eq!(app.saved.len(), 3);
        for (&i, v) in &app.saved {
            assert_eq!(app.songs[i].0.to_str(), Some(v.url().as_str()));
        }
        app.view = View::Library;
        assert_eq!(app.local_rows(), [0]);
        app.view = View::Favourites;
        assert_eq!(app.local_rows(), [1, 2, 3]);
        app.navigate(View::Playlist(id));
        app.change_membership(id, 2, false);
        assert_eq!(app.members, [0, 1, 3]);
        app.submit_editor(&Editor::Delete(id))?;
        assert_eq!(app.db.member_count(id)?, 0);
        assert!(app.db.playlists()?.is_empty());
        assert!(app.db.songs()?[2].1);
        Ok(())
    }

    #[test]
    fn player_and_cinema_buttons_pin_song_during_track_change() {
        use egui::{Event, Pos2};
        let ctx = egui::Context::default();
        let db = Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
        let mut app = Meowsic::from_library(&ctx, db).unwrap();
        app.view = View::Library;
        app.prefs.lyrics = false;
        let song = video("YouTube", "FN7ALfpGxiI");
        app.preview = Some(Preview::fixture(song.clone()));
        let mut frame = eframe::Frame::_new_kittest();
        let mut draw = |app: &mut Meowsic, events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 460.))),
                    events,
                    ..Default::default()
                },
                |ctx| app.update(ctx, &mut frame),
            )
            .shapes
        };
        let mut click = |app: &mut Meowsic, label: &str| {
            draw(app, vec![]);
            let shapes = draw(app, vec![]);
            let pos = shapes
                .iter()
                .rev()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {label}"));
            for pressed in [true, false] {
                draw(
                    app,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            pressed,
                            button: egui::PointerButton::Primary,
                            modifiers: Default::default(),
                        },
                    ],
                );
            }
        };
        click(&mut app, "♡");
        assert!(app.songs[0].1);
        click(&mut app, "+");
        assert!(matches!(app.pc.editor, Some(Editor::Pick(..))));
        click(&mut app, "+ Tạo playlist mới");
        app.preview = Some(Preview::fixture(video("SoundCloud", "artist/song")));
        app.draft = "Thư giãn".into();
        click(&mut app, "Tạo playlist");
        let id = app.playlists[0].0;
        assert_eq!(app.db.members(id).unwrap(), [0]);
        assert_eq!(app.saved[&0].url(), song.url());
        app.toggle_cinema();
        click(&mut app, "♡");
        assert!(app.songs[1].1);
        click(&mut app, "♥");
        assert!(!app.songs[1].1);
        click(&mut app, "+");
        click(&mut app, "Thêm vào · Thư giãn");
        assert_eq!(app.db.members(id).unwrap(), [0, 1]);
        click(&mut app, "+");
        click(&mut app, "Gỡ khỏi · Thư giãn");
        assert_eq!(app.db.members(id).unwrap(), [0]);
        assert!(app.pc.cinema && app.current.is_none());
    }

    #[test]
    #[ignore = "live YouTube stream and Windows audio output"]
    fn mixed_playlist_stream_and_step() {
        let ctx = egui::Context::default();
        let mut db = Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
        let v = video("YouTube", "FN7ALfpGxiI");
        db.save_video(&v).unwrap();
        let path = std::env::var("MEOWSIC_TEST_WAV").unwrap();
        db.import(&[path.clone().into()]).unwrap();
        let id = db.create_with_song("Test", &v.url()).unwrap();
        db.membership(id, &path, true).unwrap();
        let mut app = Meowsic::from_library(&ctx, db).unwrap();
        app.volume = 0.;
        app.navigate(View::Playlist(id));
        app.start_list(0, &app.members.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut wait = |app: &mut Meowsic| {
            let start = Instant::now();
            while app.download.busy() {
                assert!(start.elapsed() < Duration::from_secs(55));
                std::thread::sleep(Duration::from_millis(50));
                let _ = ctx.run(Default::default(), |ctx| app.update(ctx, &mut frame));
            }
            assert!(app.error.is_empty(), "{}", app.error);
            assert_eq!(app.current, Some(0));
            assert!(app.preview.is_some() && app.download.queue(app.preview.as_ref()).is_none());
            assert_eq!(app.queue, [0, 1]);
            std::thread::sleep(Duration::from_millis(500));
            assert!(app.audio.player.as_ref().unwrap().get_pos() > Duration::ZERO);
        };
        wait(&mut app);
        app.step(1);
        assert_eq!(app.current, Some(1), "{}", app.error);
        assert!(app.preview.is_none());
        app.step(-1);
        wait(&mut app);
        // A completed online song must use the explicit queue even when radio is off.
        app.prefs.autoplay = false;
        let end = app.audio.duration.unwrap() - Duration::from_millis(650);
        app.audio.player.as_ref().unwrap().try_seek(end).unwrap();
        let start = Instant::now();
        while app.current == Some(0) {
            assert!(start.elapsed() < Duration::from_secs(20), "{}", app.error);
            std::thread::sleep(Duration::from_millis(55));
            let _ = ctx.run(Default::default(), |ctx| app.update(ctx, &mut frame));
        }
        assert_eq!(app.current, Some(1));
        assert!(app.preview.is_none() && app.audio.player.is_some());
        assert_eq!(app.queue, [0, 1]);
    }
}
