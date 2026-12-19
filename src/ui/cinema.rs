use super::player::timeline;
use super::*;
use crate::{clock, video::Video};

impl Meowsic {
    pub(crate) fn toggle_cinema(&mut self) {
        if !self.pc.cinema && self.current.is_none() && self.preview.is_none() {
            self.error = "Hãy phát một bài hát để mở Cinema.".into();
            return;
        }
        self.pc.cinema = !self.pc.cinema;
        self.error.clear();
    }
    fn youtube_id(&self) -> Option<String> {
        self.preview
            .as_ref()?
            .video
            .as_ref()
            .filter(|v| v.source == Source::YouTube)
            .map(|v| v.id.clone())
    }
    pub(crate) fn toggle_video(&mut self) {
        self.pc.video_on = !self.pc.video_on && self.youtube_id().is_some();
        if !self.pc.video_on {
            self.pc.video = None;
        }
    }
    pub(super) fn position(&self) -> Duration {
        self.audio
            .player
            .as_ref()
            .map_or(self.resume, |p| p.get_pos().mul_f32(self.speed))
    }
    pub(super) fn track_info(&self) -> (String, String, String) {
        if let Some(i) = self.current {
            let (title, artist) = self.song_name(i);
            (
                title,
                artist,
                self.songs[i].0.to_string_lossy().into_owned(),
            )
        } else if let Some(t) = &self.preview {
            (
                t.label.clone(),
                self.art.artist.clone(),
                t.video.as_ref().map(|v| v.url()).unwrap_or_default(),
            )
        } else {
            ("Chưa phát bài hát".into(), String::new(), String::new())
        }
    }
    pub(super) fn cinema_ui(&mut self, ui: &mut Ui, visible: &[usize]) {
        let all = ui.max_rect();
        let w = all.width();
        let h = all.height();
        let color = accent(ui);
        ui.painter().rect_filled(all, 0, C::from_rgb(14, 15, 22));
        if let Some((_, tex)) = &self.art.palette {
            egui::Image::new(tex).paint_at(ui, all);
        }
        let mut mesh = egui::Mesh::default();
        for (p, a) in [
            (all.left_top(), 48),
            (all.right_top(), 10),
            (all.right_bottom(), 0),
            (all.left_bottom(), 15),
        ] {
            mesh.colored_vertex(
                p,
                C::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a),
            );
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        ui.painter().add(mesh);
        *ui.visuals_mut() = egui::Visuals::dark();
        ui.visuals_mut().weak_text_color = Some(C::from_rgb(190, 189, 201));
        ui.visuals_mut().widgets.noninteractive.fg_stroke.color = color;
        self.prefs.paint(ui, color);
        self.lyrics.duration = self.audio.duration;
        let (title, artist, key) = self.track_info();
        let id = self.youtube_id();
        let playing = self.audio.player.as_ref().is_some_and(|p| !p.is_paused());
        let pos = self.position();
        let duration = self.audio.duration.unwrap_or_default();
        let source = if id.is_some() {
            "YouTube"
        } else if self.current.is_some() && self.preview.is_none() {
            "Trong máy"
        } else if key.contains("soundcloud.com") {
            "SoundCloud"
        } else if key.contains("tiktok.com") {
            "TikTok"
        } else {
            "HTTPS"
        };
        let compact = h < 580. || w < 940.;
        let pad = if compact { 18. } else { 34. };
        let top = rect(all, pad, 10., w - pad * 2., 40.);
        let drag = ui.interact(
            rect(top, 0., 0., top.width() - 240., 40.),
            ui.id().with("cinema drag"),
            Sense::click_and_drag(),
        );
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        image(ui, rect(top, 0., 0., 27., 40.), &icons::CAT, 24., color);
        text(
            ui,
            rect(top, 35., 0., 176., 40.),
            "Meowsic Cinema Mode",
            14.,
            "bold",
            C::WHITE,
        );
        let badge = rect(top, 213., 8., 96., 24.);
        box_fill(ui, badge, 12, selection(ui), line(ui));
        center(ui, badge, source, 11., "bold", color);
        let action = |n: f32| rect(top, top.width() - 34. - n * 42., 2., 34., 36.);
        if tool(ui, action(0.), None, "×", "Đóng Cinema (Esc / F)", false).clicked() {
            self.pc.cinema = false;
        }
        let full = ui.ctx().input(|i| i.viewport().fullscreen.unwrap_or(false));
        let fs = hit(ui, action(1.), "Toàn màn hình").on_hover_text("Toàn màn hình (F11)");
        let b = action(1.).shrink2(vec2(8., 11.));
        ui.painter().rect_stroke(
            b,
            2,
            Stroke::new(1.5_f32, if full { color } else { C::WHITE }),
            StrokeKind::Inside,
        );
        if fs.clicked() || ui.input(|i| i.key_pressed(egui::Key::F11)) {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
        }
        let menu = tool(ui, action(2.), None, "···", "Video và lời bài hát", false);
        egui::Popup::menu(&menu).show(|ui| {
            if id.is_some() {
                ui.checkbox(&mut self.pc.video_on, "Video YouTube (V)");
            }
            ui.checkbox(&mut self.prefs.lyrics, "Lời bài hát (L)");
            ui.checkbox(&mut self.prefs.offset, "Căn chỉnh độ trễ");
            if ui.button("Tải lại lời bài hát").clicked() {
                self.lyrics.reload(ui.ctx(), &title, &artist);
                ui.close();
            }
            ui.add(
                egui::Slider::new(&mut self.prefs.scale, 70..=140)
                    .step_by(5.)
                    .suffix("%")
                    .text("Khung hình"),
            );
        });
        if tool(
            ui,
            action(3.),
            Some(&icons::LYRICS),
            "",
            "Lời bài hát (L)",
            self.prefs.lyrics,
        )
        .clicked()
        {
            self.prefs.lyrics = !self.prefs.lyrics;
        }
        if id.is_some()
            && pill(
                ui,
                rect(top, top.width() - 254., 5., 82., 30.),
                "Video · V",
                self.pc.video_on,
            )
        {
            self.toggle_video();
        }
        if self.pc.video_on
            && let Some(id) = id
        {
            if self.pc.video.as_ref().is_none_or(|v| v.id != id) {
                self.pc.video = Some(Video::start(
                    ui.ctx(),
                    id,
                    self.prefs.saver
                        || self.prefs.data_saver
                        || self.prefs.quality == 2
                        || (self.prefs.quality == 1 && compact),
                ));
            }
            if let Some(v) = &mut self.pc.video {
                v.update(ui.ctx(), pos, playing, self.prefs.saver);
            }
        } else {
            self.pc.video = None;
            self.pc.video_on = false;
        }
        let width = (w - pad * 2.).min(1280.);
        let gap = if compact { 24. } else { 44. };
        let left = if self.prefs.lyrics {
            (width * 0.44).min(460.)
        } else {
            width.min(710.)
        };
        let x = if self.prefs.lyrics {
            (w - width) * 0.5
        } else {
            (w - left) * 0.5
        };
        let area = rect(
            all,
            x,
            55.,
            left,
            h - 55. - if compact { 173. } else { 207. },
        );
        let tex = self
            .pc
            .video
            .as_ref()
            .and_then(|v| v.texture.as_ref())
            .or(self.art.texture.as_ref())
            .unwrap_or_else(|| self.pc.avatar.as_ref().unwrap());
        let size = tex.size_vec2();
        let is_video = self.pc.video.as_ref().is_some_and(|v| v.texture.is_some());
        let ratio = if is_video { size.x / size.y } else { 1. };
        let (frame, meta_top) =
            cinema_layout(area, ratio, is_video, self.prefs.scale as f32, compact);
        let base = meta_top - all.top();
        let radius = if is_video {
            12
        } else if self.prefs.shape == 0 {
            22
        } else {
            self.prefs.radius(frame.height().min(frame.width()))
        };
        ui.painter().add(
            egui::epaint::Shadow {
                offset: [0, 15],
                blur: 43,
                spread: 0,
                color: C::from_black_alpha(120),
            }
            .as_shape(frame, radius),
        );
        let crop = size.x.min(size.y);
        let uv = if is_video {
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.))
        } else {
            Rect::from_center_size(pos2(0.5, 0.5), vec2(crop / size.x, crop / size.y))
        };
        egui::Image::new(tex)
            .uv(uv)
            .corner_radius(radius)
            .paint_at(ui, frame);
        ui.painter().rect_stroke(
            frame,
            radius,
            Stroke::new(1_f32, C::from_white_alpha(40)),
            StrokeKind::Inside,
        );
        if let Some(video) = &self.pc.video
            && video.texture.is_none()
        {
            let msg = video.error.as_deref().unwrap_or("Đang tải video…");
            let status = rect(area, 0., frame.bottom() - area.top() - 26., left, 26.);
            box_fill(ui, status, 10, C::from_black_alpha(191), line(ui));
            text(ui, status.shrink(5.), msg, 11., "medium", C::WHITE);
        }
        let meta = rect(all, x, base, left, 57.);
        let space = if self.can_save() { 71. } else { 0. };
        text(
            ui,
            rect(meta, 0., 0., left - space, 29.),
            &title,
            if compact { 17. } else { 21. },
            "extra",
            C::WHITE,
        );
        text(
            ui,
            rect(meta, 0., 31., left - space, 22.),
            if artist.is_empty() { source } else { &artist },
            14.,
            "medium",
            muted(ui),
        );
        self.save_buttons(
            ui,
            rect(meta, left - 67., 6., 31., 34.),
            rect(meta, left - 33., 6., 31., 34.),
        );
        let y = base + if compact { 52. } else { 66. };
        if let Some(t) = timeline(
            ui,
            rect(all, x, y, left, 20.),
            "cinema seek",
            pos,
            duration,
            !duration.is_zero() && self.audio.player.is_some(),
        ) && let Some(p) = &self.audio.player
            && let Err(e) = p.try_seek(duration.mul_f32(t).div_f32(self.speed))
        {
            self.error = e.to_string();
        }
        for (dx, time) in [(0., pos), (left - 48., duration)] {
            center(
                ui,
                rect(all, x + dx, y + 20., 48., 18.),
                &clock(time.as_secs()),
                11.5,
                "medium",
                muted(ui),
            );
        }
        let bar = rect(all, x, y + 31., left, 75.);
        self.buttons(ui, bar, visible, left < 390.);
        self.sleep_menu(ui, rect(bar, 0., 25., 32., 34.));
        if tool(
            ui,
            rect(bar, left - 32., 25., 32., 34.),
            None,
            "↗",
            "Sao chép bài hát",
            false,
        )
        .clicked()
        {
            ui.ctx().copy_text(if key.starts_with("https://") {
                key.clone()
            } else {
                format!("{title} · {artist}")
            });
        }
        if self.prefs.lyrics {
            self.prepare_lyrics(ui.ctx(), &key);
            let area = rect(all, x + left + gap, 64., width - left - gap, h - 92.);
            let mut body = child(ui, area, "cinema lyrics");
            let align = [egui::Align::Min, egui::Align::Center, egui::Align::Max][self.prefs.align];
            body.with_layout(egui::Layout::top_down(align), |ui| {
                if self.lyrics.is_empty() {
                    ui.add_space(area.height() * 0.34);
                }
                self.lyrics
                    .online(ui, &title, &artist, &self.db, &key, self.prefs.offset);
                if !self.lyrics.is_empty()
                    && let Some(t) = self
                        .lyrics
                        .render(ui, pos, color, true, true, self.prefs.glow)
                    && let Some(p) = &self.audio.player
                    && let Err(e) = p.try_seek(t.div_f32(self.speed))
                {
                    self.error = e.to_string();
                }
            });
        }
        if !self.error.is_empty() {
            text(
                ui,
                rect(all, 20., h - 23., w - 40., 20.),
                &self.error,
                12.,
                "medium",
                C::LIGHT_RED,
            );
        }
    }
}
// Center the artwork and transport as a group. Keep a fixed gap even on tall displays.
fn cinema_layout(area: Rect, ratio: f32, video: bool, scale: f32, compact: bool) -> (Rect, f32) {
    let gap = if compact { 14. } else { 20. };
    let available = area.height() - gap;
    let fit = area.width().min(available * ratio);
    let natural = if video { fit * 0.88 } else { fit.min(340.) };
    let width = (natural * scale / 100.).min(fit);
    let height = width / ratio;
    let y = area.top() + (available - height) * 0.5;
    let frame = Rect::from_min_size(pos2(area.center().x - width * 0.5, y), vec2(width, height));
    (frame, frame.bottom() + gap)
}
#[test]
fn cinema_keeps_title_close_to_artwork() {
    for (w, h, compact) in [(336., 232., true), (460., 804., false), (710., 498., false)] {
        let area = Rect::from_min_size(pos2(40., 55.), vec2(w, h));
        for ratio in [1., 16. / 9., 9. / 16.] {
            for scale in [70., 100., 140.] {
                let (frame, y) = cinema_layout(area, ratio, ratio != 1., scale, compact);
                assert!(area.expand(0.01).contains_rect(frame));
                assert!((13.9..20.1).contains(&(y - frame.bottom())));
                assert!(y <= area.bottom() + 0.01);
                assert!(((frame.top() - area.top()) - (area.bottom() - y)).abs() < 0.1);
            }
        }
    }
}
