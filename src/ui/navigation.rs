use super::*;

pub(super) fn chrome(ui: &Ui, r: Rect) {
    use egui::ViewportCommand as Cmd;
    let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    let drag = ui.interact(
        rect(r, 0., 0., r.width() - 119., 42.),
        ui.id().with("drag-title"),
        Sense::click_and_drag(),
    );
    if drag.double_clicked() {
        ui.ctx().send_viewport_cmd(Cmd::Maximized(!max))
    } else if drag.drag_started() {
        ui.ctx().send_viewport_cmd(Cmd::StartDrag)
    }
    for (i, (label, cmd)) in [
        ("Thu nhỏ", Cmd::Minimized(true)),
        ("Phóng to / Thu hồi", Cmd::Maximized(!max)),
        ("Đóng", Cmd::Close),
    ]
    .into_iter()
    .enumerate()
    {
        let b = rect(r, r.width() - 119. + i as f32 * 38., 3., 37., 32.);
        let res = hit(ui, b, label).on_hover_text(label);
        let p = ui.painter();
        if res.hovered() {
            p.rect_filled(
                b,
                10,
                if i == 2 {
                    C::from_rgb(222, 40, 60)
                } else {
                    line(ui)
                },
            );
        }
        let s = Stroke::new(
            1.2_f32,
            if res.hovered() && i == 2 {
                C::WHITE
            } else {
                muted(ui)
            },
        );
        let c = b.center();
        if i == 0 {
            p.line_segment([c - vec2(5., 0.), c + vec2(5., 0.)], s);
        } else if i == 1 {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(10., 10.)),
                2,
                s,
                StrokeKind::Inside,
            );
        } else {
            for y in [-4.5, 4.5] {
                p.line_segment([c - vec2(4.5, y), c + vec2(4.5, y)], s);
            }
        }
        if res.clicked() {
            ui.ctx().send_viewport_cmd(cmd)
        }
    }
}

fn magnifier(ui: &Ui, c: egui::Pos2, col: C) {
    let stroke = Stroke::new(1.5_f32, col);
    ui.painter().circle_stroke(c - vec2(1.5, 1.5), 5.6, stroke);
    ui.painter()
        .line_segment([c + vec2(2.5, 2.5), c + vec2(7., 7.)], stroke);
}
impl Meowsic {
    pub(super) fn sidebar(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let w = r.width();
        let slim = self.pc.collapsed;
        let small = r.height() < 470.;
        let b = rect(r, 13., 12., 34., 33.);
        let menu = hit(ui, b, "Thanh bên").on_hover_text("Thu gọn / Mở thanh bên");
        if menu.hovered() {
            ui.painter().rect_filled(b, 8, line(ui));
        }
        for y in [-4., 0., 4.] {
            ui.painter().hline(
                b.center().x - 6. ..=b.center().x + 6.,
                b.center().y + y,
                Stroke::new(1.4_f32, muted(ui)),
            );
        }
        if menu.clicked() {
            self.pc.collapsed = !slim;
        }
        if !slim {
            image(
                ui,
                rect(r, 54., 13., 28., 31.),
                &icons::CAT,
                26.,
                accent(ui),
            );
            text(
                ui,
                rect(r, 88., 11., w - 90., 36.),
                "Meowsic",
                16.,
                "extra",
                fg(ui),
            );
        }
        let gap = if small { 34. } else { 47. };
        let first = if small { 51. } else { 66. };
        for (i, (view, name, icon, glyph, count)) in [
            (View::Picks, "Khám phá", Some(icons::HOME), "", None),
            (View::Youtube, "Tìm kiếm", None, "", None),
            (
                View::Favourites,
                "Yêu thích",
                None,
                "♡",
                Some(self.songs.iter().filter(|s| s.1).count()),
            ),
            (
                View::Playlists,
                "Playlist",
                None,
                "♫",
                Some(self.playlists.len()),
            ),
            (
                View::Queue,
                "Hàng đợi",
                Some(icons::QUEUE),
                "",
                Some(self.queue_count()),
            ),
            (
                View::Library,
                "Thư viện",
                Some(icons::IMPORT),
                "",
                Some(self.songs.len() - self.saved.len()),
            ),
            (View::History, "Gần đây", Some(icons::HISTORY), "", None),
            (View::Settings, "Cài đặt", Some(icons::SETTINGS), "", None),
        ]
        .into_iter()
        .enumerate()
        {
            let y = if view == View::Settings {
                r.height() - gap - 4.
            } else {
                first + gap * i as f32
            };
            let row = rect(r, 9., y, w - 18., gap - 5.);
            let res = hit(ui, row, name);
            let active = self.view == view;
            if active || res.hovered() {
                box_fill(
                    ui,
                    row,
                    12,
                    if active { selection(ui) } else { tile(ui) },
                    if active { line(ui) } else { C::TRANSPARENT },
                );
                if active {
                    ui.painter().rect_filled(
                        Rect::from_center_size(row.left_center() + vec2(3., 0.), vec2(3., 16.)),
                        2,
                        accent(ui),
                    );
                }
            }
            let tint = if active { accent(ui) } else { muted(ui) };
            let a = rect(row, 11., 0., 24., row.height());
            if let Some(icon) = icon {
                image(ui, a, &icon, 16., tint)
            } else if view == View::Youtube {
                magnifier(ui, a.center(), tint)
            } else {
                center(ui, a, glyph, 20., "medium", tint)
            }
            if !slim {
                text(
                    ui,
                    rect(row, 47., 0., row.width() - 77., row.height()),
                    name,
                    13.5,
                    if active { "bold" } else { "medium" },
                    if active { fg(ui) } else { muted(ui) },
                );
                if let Some(count) = count {
                    center(
                        ui,
                        rect(row, row.width() - 34., 0., 30., row.height()),
                        &count.to_string(),
                        11.5,
                        "medium",
                        muted(ui),
                    );
                }
            }
            if res.on_hover_text(name).clicked() {
                self.navigate(view);
            }
        }
        if slim {
            return;
        }
        let y = first + gap * 7. + 9.;
        if y > r.height() - gap - 64. {
            return;
        }
        divider(ui, r.shrink(14.), y - 14.);
        text(
            ui,
            rect(r, 18., y + 9., w - 62., 26.),
            "PLAYLIST",
            10.5,
            "bold",
            muted(ui),
        );
        if tool(
            ui,
            rect(r, w - 43., y + 8., 26., 26.),
            None,
            "+",
            "Tạo playlist",
            false,
        )
        .clicked()
        {
            self.open_editor(Editor::Create(None));
        }
        let list = rect(r, 10., y + 41., w - 20., r.height() - y - gap - 50.);
        egui::ScrollArea::vertical().show(&mut child(ui, list, "playlists"), |ui| {
            if self.playlists.is_empty() {
                if pill(
                    ui,
                    rect(list, 7., 1., list.width() - 14., 32.),
                    "+ Tạo playlist",
                    false,
                ) {
                    self.open_editor(Editor::Create(None));
                }
            }
            for n in 0..self.playlists.len() {
                let (id, name) = self.playlists[n].clone();
                let (row, res) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 46.), Sense::click());
                if !ui.is_rect_visible(row) {
                    continue;
                }
                let count = *self
                    .pc
                    .playlist_counts
                    .entry(id)
                    .or_insert_with(|| self.db.member_count(id).unwrap_or(0));
                if res.hovered() || self.view == View::Playlist(id) {
                    box_fill(ui, row, 9, tile(ui), C::TRANSPARENT)
                }
                let img = rect(row, 6., 7., 32., 32.);
                box_fill(ui, img, 7, selection(ui), C::TRANSPARENT);
                center(ui, img, "♫", 15., "bold", accent(ui));
                text(
                    ui,
                    rect(row, 49., 4., row.width() - 54., 20.),
                    &name,
                    12.,
                    "medium",
                    fg(ui),
                );
                text(
                    ui,
                    rect(row, 49., 25., row.width() - 54., 16.),
                    &format!("{count} bài hát"),
                    10.5,
                    "regular",
                    muted(ui),
                );
                if res
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.navigate(View::Playlist(id));
                }
            }
        });
    }
    pub(crate) fn submit_search(&mut self) {
        let q = self.query.trim().to_owned();
        if self.pc.filter == Filter::Local {
            self.view = View::Library;
            return;
        }
        if q.is_empty() {
            self.navigate(View::Picks);
            return;
        }
        let source = match self.pc.filter {
            _ if q.contains("tiktok.com/") => Source::TikTok,
            _ if q.contains("soundcloud.com/") => Source::SoundCloud,
            Filter::Tiktok => Source::TikTok,
            Filter::SoundCloud => Source::SoundCloud,
            _ => Source::YouTube,
        };
        self.youtube.submit(
            &self.context,
            source,
            q,
            self.pc.filter == Filter::All && source == Source::YouTube,
        );
        self.error.clear();
        self.view = View::Youtube;
    }

    fn topbar(&mut self, ui: &mut Ui) -> f32 {
        let r = ui.max_rect();
        chrome(ui, r);
        let w = r.width();
        let results = self.view == View::Youtube;
        let compact = results && w < 790.;
        let extras = if !results {
            0.
        } else if compact {
            130.
        } else {
            202.
        };
        let width = if results {
            w - if compact { 148. } else { 210. } - extras
        } else {
            (w - 226.).min(480.)
        };
        let search = rect(r, 19., 11., width, 36.);
        let field_id = ui.id().with("query");
        let focused = ui.memory(|m| m.has_focus(field_id));
        box_fill(
            ui,
            search,
            20,
            tile(ui),
            if focused { accent(ui) } else { C::TRANSPARENT },
        );
        magnifier(ui, search.left_center() + vec2(18., 0.), muted(ui));
        let hint = if self.pc.filter == Filter::Local {
            "Tìm trong thư viện"
        } else {
            "Tìm bài hát, nghệ sĩ, bản remix…"
        };
        let key_hint = search.width() > 410.;
        let field = rect(
            search,
            34.,
            1.,
            search.width() - if key_hint { 183. } else { 155. },
            34.,
        );
        let input = ui.put(
            field,
            egui::TextEdit::singleline(&mut self.query)
                .id(field_id)
                .margin(egui::Margin::symmetric(0, 6))
                .frame(false)
                .font(font(13.5, "regular"))
                .hint_text(hint)
                .desired_width(field.width())
                .char_limit(512)
                .clip_text(true),
        );
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::K))
            || (!ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::Slash)))
        {
            input.request_focus();
        }

        if key_hint {
            let key = rect(search, search.width() - 142., 8., 19., 20.);
            box_fill(ui, key, 5, tile(ui), line(ui));
            center(ui, key, "/", 11., "regular", muted(ui));
            if hit(ui, key, "Tập trung tìm kiếm").clicked() {
                input.request_focus();
            }
        }
        if tool(
            ui,
            rect(search, search.width() - 117., 4., 27., 28.),
            Some(&icons::PASTE),
            "",
            "Dán",
            false,
        )
        .clicked()
        {
            input.request_focus();
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        let clear = rect(search, search.width() - 88., 4., 26., 28.);
        if tool(ui, clear, None, "×", "Xóa", false).clicked() {
            self.query.clear();
            if self.view == View::Youtube {
                self.navigate(View::Picks);
            }
        }
        if button(ui, rect(search, search.width() - 59., 3., 55., 30.), "Tìm")
            || (input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
        {
            self.submit_search();
        }
        if results {
            let start = search.right() - r.left() + 5.;
            let slot = |x| rect(r, start + x, 12., 30., 33.);
            let refresh = hit(ui, slot(0.), "Tải lại kết quả").on_hover_text("Tải lại kết quả");
            let c = slot(0.).center();
            let pen = Stroke::new(
                1.5_f32,
                if refresh.hovered() {
                    accent(ui)
                } else {
                    muted(ui)
                },
            );
            ui.painter().add(egui::Shape::line(
                (0..=21)
                    .map(|i| c + Vec2::angled(-0.35 + i as f32 * 0.25) * 6.)
                    .collect(),
                pen,
            ));
            ui.painter()
                .line_segment([c + vec2(1., -6.), c + vec2(-2., -9.)], pen);
            ui.painter()
                .line_segment([c + vec2(1., -6.), c + vec2(-2., -3.)], pen);
            if refresh.clicked() && !self.query.trim().is_empty() {
                self.submit_search();
            }
            self.sleep_menu(ui, slot(31.));
            let mode = rect(r, start + 64., 13., if compact { 30. } else { 96. }, 31.);
            let button = hit(ui, mode, "Đổi giao diện")
                .on_hover_text(format!("Giao diện · {}", self.mode.label()));
            box_fill(
                ui,
                mode,
                16,
                if button.hovered() {
                    selection(ui)
                } else {
                    tile(ui)
                },
                line(ui),
            );
            if compact {
                let c = mode.center();
                ui.painter()
                    .circle_stroke(c, 6.5, Stroke::new(1.3_f32, muted(ui)));
                ui.painter().add(egui::Shape::convex_polygon(
                    (0..=16)
                        .map(|n| {
                            c + Vec2::angled((n as f32 / 16. + 0.5) * std::f32::consts::PI) * 6.
                        })
                        .collect(),
                    muted(ui),
                    Stroke::NONE,
                ));
            } else {
                center(ui, mode, self.mode.label(), 12., "bold", fg(ui));
            }
            if button.clicked() {
                self.appearance(match self.mode {
                    Mode::Dark => Mode::Light,
                    Mode::Light => Mode::Glass,
                    Mode::Glass => Mode::Dark,
                });
            }
            let panel = slot(if compact { 96. } else { 164. });
            let open = hit(ui, panel, "Bảng đang phát").on_hover_text("Lời bài hát và hàng đợi");
            let c = panel.center();
            let pen = Stroke::new(
                1.45_f32,
                if open.hovered() {
                    accent(ui)
                } else {
                    muted(ui)
                },
            );
            ui.painter().rect_stroke(
                Rect::from_center_size(c, vec2(15., 13.)),
                2,
                pen,
                StrokeKind::Inside,
            );
            ui.painter()
                .line_segment([c + vec2(2., -6.), c + vec2(2., 6.)], pen);
            if open.clicked() {
                self.toggle_panel(self.pc.queue_tab);
            }
        }
        if !compact {
            let avatar_area = rect(r, w - 179., 11., 34., 34.);
            avatar(ui, self.pc.avatar.as_ref().unwrap(), avatar_area, 17);
            ui.painter()
                .circle_stroke(avatar_area.center(), 18., Stroke::new(1.5_f32, accent(ui)));
            if hit(ui, avatar_area, "Khách")
                .on_hover_text(format!("{} · Gần đây", self.prefs.name))
                .clicked()
            {
                self.navigate(View::History);
            }
        }
        if self.view != View::Youtube {
            return 62.;
        }
        let mut x = 20.;
        for (f, label, width) in [
            (Filter::All, "Tất cả", 71.),
            (Filter::Youtube, "YouTube", 85.),
            (Filter::SoundCloud, "SoundCloud", 103.),
            (Filter::Tiktok, "TikTok", 73.),
            (Filter::Local, "Trong máy", 96.),
        ] {
            if pill(ui, rect(r, x, 60., width, 29.), label, self.pc.filter == f) {
                self.pc.filter = f;
                if f == Filter::Local {
                    self.view = View::Library
                } else if !self.query.trim().is_empty() {
                    self.submit_search()
                }
            }
            x += width + 7.;
        }

        103.
    }
    pub(super) fn stage(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let top = if self.view == View::Settings {
            chrome(ui, r);
            43.
        } else {
            self.topbar(ui)
        };

        let content = rect(r, 18., top, r.width() - 36., r.height() - top - 12.);
        let mut content = child(ui, content, "content");
        let ui = &mut content;
        if !self.error.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("×").clicked() {
                    self.error.clear();
                }
                ui.colored_label(C::LIGHT_RED, &self.error);
            });
        }
        if self.download.busy() && self.view != View::Youtube {
            ui.label("Đang tải nhạc…");
            self.download.cancel_button(ui);
        }
        match self.view {
            View::Picks => self.home(ui),
            View::Youtube => {
                let pending = self.download.preview_pending();
                if let Some((action, video)) = self.youtube.results(
                    ui,
                    &mut self.download,
                    self.preview.as_ref().and_then(|p| p.video.as_ref()),
                    |v| {
                        self.saved
                            .iter()
                            .any(|(i, s)| s.source == v.source && s.id == v.id && self.songs[*i].1)
                    },
                    self.pc.export.as_ref().map(|e| e.url.as_str()),
                ) {
                    self.result_action(action, video);
                }
                if !pending && self.download.preview_pending() {
                    self.error.clear();
                }
            }
            View::Settings => self.settings_view(ui),
            View::Playlists => self.playlist_grid(ui),
            _ => self.library_page(ui),
        }
    }
}
