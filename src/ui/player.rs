use super::*;
use crate::{Repeat, clock, shuffle};

pub(super) fn slider(ui: &Ui, r: Rect, name: &str, fraction: f32, enabled: bool) -> Option<f32> {
    let response = ui.interact(
        r,
        ui.id().with(name),
        if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );
    let bar = Rect::from_center_size(r.center(), vec2(r.width(), 4.));
    let changed = if enabled && (response.clicked() || response.dragged()) {
        response
            .interact_pointer_pos()
            .map(|p| ((p.x - r.left()) / r.width()).clamp(0., 1.))
    } else {
        None
    };
    let value = changed.unwrap_or(fraction).clamp(0., 1.);
    let active = Rect::from_min_size(bar.min, vec2(value * bar.width(), 4.));
    ui.painter().rect_filled(bar, 3, line(ui));
    ui.painter().rect_filled(active, 3, fg(ui));
    if enabled && (response.hovered() || response.dragged()) {
        ui.painter()
            .circle_filled(active.right_center(), 5., fg(ui));
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("Âm lượng {:.0}%", value * 100.));
    }
    changed
}
// Preview while scrubbing and commit once, avoiding a network seek on every frame.
pub(super) fn timeline(
    ui: &Ui,
    r: Rect,
    name: &str,
    at: Duration,
    total: Duration,
    enabled: bool,
) -> Option<f32> {
    let enabled = enabled && !total.is_zero();
    let res = ui.interact(
        r,
        ui.id().with(name),
        if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );
    let hover = enabled && (res.hovered() || res.dragged());
    let target = res
        .interact_pointer_pos()
        .or_else(|| ui.ctx().pointer_hover_pos())
        .map(|p| ((p.x - r.left()) / r.width().max(1.)).clamp(0., 1.));
    let current = (at.as_secs_f32() / total.as_secs_f32().max(0.001)).clamp(0., 1.);
    let value = if res.dragged() {
        target.unwrap_or(current)
    } else {
        current
    };
    let h = if hover { 6. } else { 4. };
    let bar = Rect::from_center_size(r.center(), vec2(r.width(), h));
    let x = bar.left() + value * bar.width();
    let p = ui.painter();
    p.rect_filled(bar, 4, muted(ui).gamma_multiply(0.32));
    if enabled {
        let tint = accent(ui);
        if value > 0. {
            p.rect_filled(Rect::from_min_max(bar.min, pos2(x, bar.bottom())), 4, tint);
        }
        p.circle_filled(pos2(x, bar.center().y), if hover { 6. } else { 4. }, tint);
        if hover && let Some(t) = target {
            let tx = bar.left() + t * bar.width();
            let y = bar.center().y;
            p.circle_filled(pos2(tx, y), 5., fg(ui));
            let tip = Rect::from_center_size(
                pos2(
                    tx.clamp(bar.left() + 34., bar.right().max(bar.left() + 68.) - 34.),
                    y - 24.,
                ),
                vec2(66., 25.),
            );
            let overlay = ui
                .ctx()
                .layer_painter(egui::LayerId::new(egui::Order::Tooltip, res.id));
            overlay.rect_filled(tip, 8, C::from_rgb(31, 31, 37));
            overlay.text(
                tip.center(),
                egui::Align2::CENTER_CENTER,
                clock(total.mul_f32(t).as_secs()),
                font(12., "bold"),
                C::WHITE,
            );
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
    if enabled && (res.clicked() || res.drag_stopped()) {
        target
    } else {
        None
    }
}
impl Meowsic {
    pub(super) fn sleep_menu(&mut self, ui: &mut Ui, r: Rect) {
        let res = tool(
            ui,
            r,
            Some(&icons::HISTORY),
            "",
            "Hẹn giờ ngủ",
            self.pc.sleep.is_some(),
        );
        egui::Popup::menu(&res).show(|ui| {
            ui.strong("Hẹn giờ ngủ");
            if let Some(end) = self.pc.sleep {
                ui.label(format!(
                    "Còn {}",
                    clock(end.saturating_duration_since(Instant::now()).as_secs())
                ));
                if ui.button("Hủy hẹn giờ").clicked() {
                    self.pc.sleep = None;
                    ui.close();
                }
            }
            for n in [5, 15, 30, 45, 60] {
                if ui.button(format!("{n} phút")).clicked() {
                    self.pc.sleep = Some(Instant::now() + Duration::from_secs(n * 60));
                    ui.close();
                }
            }
        });
    }
    pub(super) fn volume(&mut self, value: f32) {
        self.volume = value.clamp(0., 1.);
        if let Some(player) = &self.audio.player {
            player.set_volume(crate::audio::gain(self.volume));
        }
    }
    fn mute(&mut self) {
        if self.volume > 0. {
            self.pc.unmute = self.volume;
            self.volume(0.);
        } else {
            self.volume(if self.pc.unmute > 0. {
                self.pc.unmute
            } else {
                crate::audio::DEFAULT_VOLUME
            });
        }
    }
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context, visible: &[usize]) {
        if ctx.wants_keyboard_input() || self.pc.editor.is_some() || self.pc.link {
            return;
        }
        use egui::Key::*;
        let pressed = |key| ctx.input(|i| i.modifiers.is_none() && i.key_pressed(key));
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Comma)) {
            self.pc.cinema = false;
            self.pc.panel = None;
            self.navigate(View::Settings);
        }
        if pressed(F) {
            self.toggle_cinema();
        }
        if self.pc.cinema {
            if pressed(Escape) {
                self.pc.cinema = false;
            }
            if pressed(L) {
                self.prefs.lyrics = !self.prefs.lyrics;
            }
            if pressed(V) {
                self.toggle_video();
            }
        }
        if pressed(ArrowLeft) || pressed(ArrowRight) {
            if let Some(p) = &self.audio.player {
                let current = p.get_pos().mul_f32(self.speed);
                let delta = Duration::from_secs(5);
                let time = if pressed(ArrowLeft) {
                    current.saturating_sub(delta)
                } else {
                    (current + delta).min(self.audio.duration.unwrap_or(Duration::MAX))
                };
                if let Err(e) = p.try_seek(time.div_f32(self.speed)) {
                    self.error = e.to_string();
                }
            }
        }
        if pressed(Space) {
            self.toggle(visible);
        }
        if !self.pc.cinema && pressed(L) {
            self.toggle_panel(false);
        }
        if pressed(Q) {
            self.pc.cinema = false;
            self.toggle_panel(true);
        }
        if pressed(M) {
            self.mute();
        }
        if pressed(H) {
            self.like_current();
        }
        if pressed(ArrowUp) {
            self.volume(self.volume + 0.02);
        }
        if pressed(ArrowDown) {
            self.volume(self.volume - 0.02);
        }
        if ctx.input(|i| i.modifiers.shift && i.key_pressed(ArrowLeft)) {
            self.step(-1);
        }
        if ctx.input(|i| i.modifiers.shift && i.key_pressed(ArrowRight)) {
            self.step(1);
        }
    }
    pub(super) fn transport_bar(&mut self, ui: &mut Ui, visible: &[usize]) {
        let r = ui.max_rect();
        let w = r.width();
        let compact = w <= 1020.;
        let mid = if compact { 244. } else { 316. };
        let x = (w - mid) * 0.5;
        let cover = rect(r, 16., 18., 48., 48.);
        let texture = self
            .art
            .texture
            .as_ref()
            .unwrap_or_else(|| self.pc.avatar.as_ref().unwrap());
        if self.preview.is_some() && self.art.texture.is_some() {
            let size = texture.size_vec2();
            let side = size.x.min(size.y);
            let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(side / size.x, side / size.y));
            egui::Image::new(texture)
                .uv(uv)
                .corner_radius(self.prefs.radius(cover.width()))
                .paint_at(ui, cover);
        } else {
            avatar(ui, texture, cover, self.prefs.radius(cover.width()));
        }
        if hit(ui, cover, "Cinema")
            .on_hover_text("Cinema / Karaoke (F)")
            .clicked()
        {
            self.toggle_cinema();
        }
        let controls = if compact { 65. } else { 95. };
        let label = rect(
            r,
            cover.right() - r.left() + 10.,
            20.,
            x - controls - 85.,
            46.,
        );
        let (name, artist) = if let Some(i) = self.current {
            self.song_name(i)
        } else if let Some(p) = &self.preview {
            (
                p.label.clone(),
                if self.art.artist.is_empty() {
                    "HTTPS".into()
                } else {
                    self.art.artist.clone()
                },
            )
        } else {
            (
                "Chưa phát bài hát nào".into(),
                "Chọn một bài hát để bắt đầu".into(),
            )
        };
        text(
            ui,
            rect(label, 0., 0., label.width(), 23.),
            &name,
            13.5,
            "bold",
            fg(ui),
        );
        text(
            ui,
            rect(label, 0., 24., label.width(), 19.),
            if self.audio.player.as_ref().is_some_and(|p| p.buffering()) {
                "Đang đệm nhạc…"
            } else {
                &artist
            },
            12.,
            "regular",
            muted(ui),
        );
        if hit(ui, label, "Đang phát").on_hover_text(name).clicked() {
            self.pc.panel = Some(!self.show_panel());
        }
        self.save_buttons(
            ui,
            rect(r, x - controls, 28., 28., 32.),
            rect(r, x - controls + 30., 28., 28., 32.),
        );
        if !compact {
            let monitor = rect(r, x - 36., 28., 28., 32.);
            let cinema = hit(ui, monitor, "Cinema (F)").on_hover_text("Cinema / Karaoke (F)");
            let c = monitor.center();
            let pen = Stroke::new(
                1.6_f32,
                if cinema.hovered() {
                    accent(ui)
                } else {
                    muted(ui)
                },
            );
            ui.painter().rect_stroke(
                Rect::from_center_size(c - vec2(0., 1.), vec2(17., 12.)),
                2,
                pen,
                StrokeKind::Inside,
            );
            ui.painter()
                .line_segment([c + vec2(-5., 7.), c + vec2(5., 7.)], pen);
            if cinema.clicked() {
                self.toggle_cinema();
            }
        }
        self.buttons(ui, rect(r, 0., 0., w, 76.), visible, compact);
        let at = self
            .audio
            .player
            .as_ref()
            .map_or(self.resume, |p| p.get_pos().mul_f32(self.speed));
        let duration = self.audio.duration.unwrap_or_default();
        let time = format!("{} / {}", clock(at.as_secs()), clock(duration.as_secs()));
        if !compact {
            center(
                ui,
                rect(r, w / 2. + 128., 29., 94., 28.),
                &time,
                11.,
                "medium",
                muted(ui),
            );
        } else {
            center(
                ui,
                rect(r, w / 2. - 44., 62., 88., 14.),
                &time,
                9.,
                "medium",
                muted(ui),
            );
        }
        if let Some(value) = timeline(
            ui,
            rect(r, 23., 0., w - 46., 19.),
            "seek",
            at,
            duration,
            self.audio.player.is_some(),
        ) && let Some(player) = &self.audio.player
            && let Err(e) = player.try_seek(duration.mul_f32(value).div_f32(self.speed))
        {
            self.error = e.to_string();
        }
        let length = if compact {
            (w / 2. - 302.).clamp(43., 80.)
        } else {
            (w / 2. - 464.).clamp(37., 92.)
        };
        let right = w - length - 19.;
        let pos = |n: f32| rect(r, right - n, 28., 30., 32.);
        if tool(
            ui,
            pos(175.),
            Some(&icons::LYRICS),
            "",
            "Lời bài hát (L)",
            self.show_panel() && !self.pc.queue_tab,
        )
        .clicked()
        {
            self.toggle_panel(false);
        }
        if tool(
            ui,
            pos(142.),
            Some(&icons::QUEUE),
            "",
            "Hàng đợi (Q)",
            self.show_panel() && self.pc.queue_tab,
        )
        .clicked()
        {
            self.toggle_panel(true);
        }
        if !compact {
            self.sleep_menu(ui, pos(208.));
        }
        let speed = rect(r, right - 107., 31., 42., 26.);
        box_fill(ui, speed, 14, C::from_white_alpha(10), line(ui));
        center(ui, speed, &format!("{}x", self.speed), 11., "bold", fg(ui));
        let rate = hit(ui, speed, "Tốc độ phát").on_hover_text("Tốc độ phát nhạc");
        egui::Popup::menu(&rate).show(|ui| {
            for (index, value) in crate::preferences::RATES.into_iter().enumerate() {
                if ui
                    .selectable_label(self.speed == value, format!("{value}×"))
                    .clicked()
                {
                    match self.audio.change_speed(value) {
                        Ok(()) => {
                            self.speed = value;
                            self.prefs.speed = index;
                        }
                        Err(e) => self.error = e.to_string(),
                    }
                    ui.close();
                }
            }
        });
        if tool(
            ui,
            pos(65.),
            Some(&icons::SETTINGS),
            "",
            "Bộ chỉnh âm",
            false,
        )
        .clicked()
        {
            self.effects_open = true;
        }
        if tool(
            ui,
            pos(33.),
            Some(&icons::VOLUME),
            "",
            "Tắt / bật tiếng (M)",
            self.volume == 0.,
        )
        .clicked()
        {
            self.mute();
        }
        if let Some(value) = slider(
            ui,
            rect(r, right, 32., length, 24.),
            "volume",
            self.volume,
            true,
        ) {
            self.volume(value);
        }
    }
    pub(super) fn buttons(&mut self, ui: &mut Ui, r: Rect, visible: &[usize], compact: bool) {
        let w = r.width();
        let step = if compact { 40. } else { 52. };
        let transport = |i: f32| rect(r, w / 2. + i * step - 17., 25., 34., 34.);
        if tool(
            ui,
            transport(-2.),
            Some(&icons::SHUFFLE),
            "",
            "Trộn hàng đợi",
            false,
        )
        .clicked()
        {
            if !self.download.shuffle_next(self.preview.as_ref()) {
                if self.queue.is_empty() {
                    self.queue = visible.to_vec();
                }
                let start = self
                    .queue
                    .iter()
                    .position(|i| Some(*i) == self.current)
                    .map_or(0, |i| i + 1);
                shuffle(&mut self.queue[start..], None);
            }
        }
        if tool(
            ui,
            transport(-1.),
            Some(&icons::PREVIOUS),
            "",
            "Bài trước",
            false,
        )
        .clicked()
        {
            self.step(-1);
        }
        let play = rect(r, w / 2. - 22., 20., 44., 44.);
        let playing = self.audio.player.as_ref().is_some_and(|p| !p.is_paused());
        let res = hit(ui, play, "Phát / Tạm dừng").on_hover_text("Phát / Tạm dừng (Space)");
        ui.painter().circle_filled(
            play.center(),
            if res.hovered() { 23. } else { 22. },
            accent(ui),
        );
        image(
            ui,
            play,
            if playing { &icons::PAUSE } else { &icons::PLAY },
            25.,
            C::WHITE,
        );
        if res.clicked() {
            self.toggle(visible);
        }
        if tool(
            ui,
            transport(1.),
            Some(&icons::NEXT),
            "",
            "Bài tiếp theo",
            false,
        )
        .clicked()
        {
            self.step(1);
        }
        if tool(
            ui,
            transport(2.),
            Some(&icons::REPEAT),
            "",
            "Lặp lại",
            self.repeat != Repeat::Off,
        )
        .clicked()
        {
            self.repeat = match self.repeat {
                Repeat::Off => Repeat::All,
                Repeat::All => Repeat::One,
                Repeat::One => Repeat::Off,
            };
        }
        if self.repeat == Repeat::One {
            center(
                ui,
                transport(2.).translate(vec2(11., -11.)),
                "1",
                11.,
                "bold",
                fg(ui),
            );
        }
    }
    pub(super) fn now_playing(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        super::navigation::chrome(ui, r);
        if tool(
            ui,
            rect(r, 14., 10., 32., 32.),
            None,
            "←",
            "Quay lại",
            false,
        )
        .clicked()
            || ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.pc.panel = None;
        }
        text(
            ui,
            rect(r, 53., 10., 130., 32.),
            "ĐANG PHÁT",
            11.,
            "bold",
            muted(ui),
        );
        let left = r.width() * 0.45;
        let side = (left - 88.).min(r.height() - 189.).max(100.);
        let cover = Rect::from_center_size(
            r.min + vec2(left / 2., (r.height() - 42.) / 2.),
            vec2(side, side),
        );
        let texture = self
            .art
            .texture
            .as_ref()
            .unwrap_or_else(|| self.pc.avatar.as_ref().unwrap());
        let img = cover;
        avatar(ui, texture, img, 18);
        let (title, artist) = if let Some(i) = self.current {
            self.song_name(i)
        } else if let Some(track) = &self.preview {
            if let Some(v) = &track.video
                && v.source == crate::youtube::Source::YouTube
            {
                let (name, artist) = crate::lyrics::song_query(&v.title, &v.artist);
                (name.to_owned(), artist.to_owned())
            } else {
                (track.label.clone(), self.art.artist.clone())
            }
        } else {
            ("Chưa phát nhạc".into(), String::new())
        };
        let y = img.bottom() - r.top() + 16.;
        let mut label = egui::text::LayoutJob::simple_singleline(title, font(19., "extra"), fg(ui));
        label.wrap = egui::text::TextWrapping::truncate_at_width(left - 40.);
        let label = ui.painter().layout_job(label);
        ui.painter()
            .galley(r.min + vec2((left - label.size().x) / 2., y), label, fg(ui));
        center(
            ui,
            rect(r, 10., y + 29., left - 20., 23.),
            &artist,
            13.,
            "medium",
            muted(ui),
        );
        self.right(&mut shell(
            ui,
            rect(r, left, 51., r.width() - left - 19., r.height() - 69.),
            "up-next",
        ));
    }
    pub(super) fn right(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let w = r.width();
        let a = (w - 59.) / 2.;
        for (i, label, icon) in [
            (0, "Lời bài hát".to_owned(), icons::LYRICS),
            (
                1,
                format!("Hàng đợi ({})", self.queue_count()),
                icons::QUEUE,
            ),
        ] {
            let area = rect(r, 10. + i as f32 * (a + 5.), 10., a, 32.);
            let res = hit(ui, area, &label);
            let active = (i == 1) == self.pc.queue_tab;
            if active || res.hovered() {
                box_fill(
                    ui,
                    area,
                    10,
                    if active { selection(ui) } else { line(ui) },
                    C::TRANSPARENT,
                );
            }
            let c = if active { accent(ui) } else { muted(ui) };
            if a > 116. {
                image(ui, rect(area, 9., 0., 16., 32.), &icon, 14., c);
            }
            center(
                ui,
                area.translate(vec2(if a > 116. { 8. } else { 0. }, 0.)),
                &label,
                12.,
                "bold",
                c,
            );
            if res.clicked() {
                self.pc.queue_tab = i == 1;
            }
        }
        if tool(
            ui,
            rect(r, w - 37., 11., 27., 30.),
            None,
            "×",
            "Thu gọn bảng phải",
            false,
        )
        .clicked()
        {
            self.pc.panel = Some(false);
        }
        divider(ui, r, 52.);
        let mut body = child(
            ui,
            rect(r, 12., 64., w - 24., r.height() - 78.),
            "right-body",
        );
        let ui = &mut body;
        if self.pc.queue_tab {
            if self.online_rows(ui) {
                return;
            }
            ui.horizontal(|ui| {
                ui.weak("Tiếp theo trong hàng chờ");
                if ui.small_button("Xóa hết").clicked() {
                    self.queue.clear();
                }
            });
            if self.queue.is_empty() {
                ui.weak("Hàng đợi trống.");
            }
            self.rows(ui, &self.queue.clone(), true);
        } else if self.current.is_some() || self.preview.as_ref().is_some_and(|p| p.video.is_some())
        {
            let (name, artist, key) = if let Some(i) = self.current {
                let (name, artist) = self.song_name(i);
                (name, artist, self.songs[i].0.to_string_lossy().into_owned())
            } else {
                let Some(video) = self.preview.as_ref().and_then(|p| p.video.as_ref()) else {
                    return;
                };
                (video.title.clone(), video.artist.clone(), video.url())
            };
            self.prepare_lyrics(ui.ctx(), &key);
            self.lyrics
                .online(ui, &name, &artist, &self.db, &key, self.prefs.offset);
            if self.preview.is_some() && self.lyrics.is_empty() {
                return;
            }
            let position = self
                .audio
                .player
                .as_ref()
                .map_or(self.resume, |p| p.get_pos().mul_f32(self.speed));
            ui.with_layout(
                egui::Layout::top_down(
                    [egui::Align::Min, egui::Align::Center, egui::Align::Max][self.prefs.align],
                ),
                |ui| {
                    if let Some(time) =
                        self.lyrics
                            .render(ui, position, accent(ui), true, false, self.prefs.glow)
                        && let Some(p) = &self.audio.player
                        && let Err(e) = p.try_seek(time.div_f32(self.speed))
                    {
                        self.error = e.to_string();
                    }
                },
            );
        } else {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() / 2. - 55.).max(0.));
                ui.label(egui::RichText::new("♪").size(40.).color(accent(ui)));
                ui.weak("Chọn một bài hát để xem lời đồng bộ Karaoke từ LRCLIB.");
            });
        }
    }
}
impl Meowsic {
    pub(super) fn queue_count(&self) -> usize {
        self.download
            .queue(self.preview.as_ref())
            .map_or(self.queue.len(), |(rows, _)| rows.len())
    }
    pub(super) fn online_rows(&mut self, ui: &mut Ui) -> bool {
        let Some((rows, at)) = self.download.queue(self.preview.as_ref()) else {
            return false;
        };
        let mut selected = None;
        let mut clear = false;
        let mut mix = false;
        ui.horizontal_wrapped(|ui| {
            let platform = match rows[at].source {
                crate::youtube::Source::YouTube => "YouTube",
                crate::youtube::Source::SoundCloud => "SoundCloud",
                crate::youtube::Source::TikTok => "TikTok",
            };
            ui.strong(format!("{platform} · {} / {}", at + 1, rows.len()));
            if at + 1 < rows.len() {
                mix = ui.small_button("Trộn bài sau").clicked();
                clear = ui.small_button("Xóa bài sau").clicked();
            }
        });
        if !self.download.fixed_order()
            && (self.download.station()
                || (rows[at].source != crate::youtube::Source::TikTok
                    && self.prefs.autoplay
                    && !self.download.economical))
        {
            ui.add_space(6.);
            let status = self.download.radio.status();
            ui.horizontal(|ui| {
                ui.strong("Khám phá");
                ui.colored_label(accent(ui), format!("{}%", self.prefs.discovery));
                if rows[at].is_vpop() {
                    ui.weak("·  V-Pop");
                }
                if ui.available_width() > 178. && !status.is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.weak(&status);
                    });
                }
            });
            ui.scope(|ui| {
                ui.spacing_mut().slider_width = (ui.available_width() - 6.).max(80.);
                ui.visuals_mut().selection.bg_fill = accent(ui);
                ui.add(
                    egui::Slider::new(&mut self.prefs.discovery, 0..=100)
                        .trailing_fill(true)
                        .show_value(false),
                )
                .on_hover_text("Từ 60% có thể tra tên nghệ sĩ trên MusicBrainz và ListenBrainz.");
            });
            ui.horizontal(|ui| {
                ui.weak("Quen thuộc");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak("Mới lạ");
                });
            });
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("online-queue")
            .show(ui, |ui| {
                for (i, v) in rows.iter().enumerate() {
                    let w = ui.available_width();
                    let (r, res) = ui.allocate_exact_size(vec2(w, 54.), Sense::click());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let (name, artist) = if v.source == crate::youtube::Source::YouTube {
                        crate::lyrics::song_query(&v.title, &v.artist)
                    } else {
                        (v.title.as_str(), v.artist.as_str())
                    };
                    if i == at || res.hovered() {
                        ui.painter().rect_filled(
                            r,
                            9,
                            if i == at { selection(ui) } else { line(ui) },
                        );
                    }
                    let color = if i == at {
                        accent(ui)
                    } else if i < at {
                        muted(ui)
                    } else {
                        fg(ui)
                    };
                    center(
                        ui,
                        rect(r, 0., 0., 34., 54.),
                        &format!("{}", i + 1),
                        12.,
                        "bold",
                        color,
                    );
                    text(ui, rect(r, 36., 5., w - 86., 22.), name, 14., "bold", color);
                    text(
                        ui,
                        rect(r, 36., 28., w - 44., 19.),
                        artist,
                        12.,
                        "medium",
                        muted(ui),
                    );
                    center(
                        ui,
                        rect(r, w - 49., 0., 46., 54.),
                        &v.duration,
                        11.,
                        "medium",
                        muted(ui),
                    );
                    if res.on_hover_text(&v.title).clicked() {
                        selected = Some(v.clone());
                    }
                }
            });
        if clear {
            self.download.clear_next(at);
        }
        if mix {
            self.download.shuffle_next(self.preview.as_ref());
        }
        if let Some(v) = selected {
            self.download.play_result(ui.ctx().clone(), v);
        }
        true
    }
}
#[test]
fn timeline_previews_and_seeks_on_release() {
    use egui::{Event, PointerButton};
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx, &Default::default());
    let step = |x: f32, button: Option<bool>, seconds: u64| {
        let pos = pos2(x, 40.);
        let mut events = vec![Event::PointerMoved(pos)];
        if let Some(pressed) = button {
            events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
        }
        let mut seek = None;
        let output = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let r = Rect::from_min_size(pos2(50., 30.), vec2(200., 20.));
                    seek = timeline(
                        ui,
                        r,
                        "scrub",
                        Duration::from_secs(5),
                        Duration::from_secs(seconds),
                        true,
                    );
                });
            },
        );
        (
            seek,
            output
                .shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="1:30")),
        )
    };
    step(100., None, 120);
    assert_eq!(step(100., Some(true), 120).0, None);
    assert_eq!(step(200., None, 120), (None, true));
    assert_eq!(step(200., Some(false), 120).0, Some(0.75));
    step(100., Some(true), 120);
    assert_eq!(step(100., Some(false), 120).0, Some(0.25));
    step(100., Some(true), 0);
    assert_eq!(step(100., Some(false), 0).0, None);
}
