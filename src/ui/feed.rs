use super::*;

impl Meowsic {
    pub(crate) fn song_name(&self, i: usize) -> (String, String) {
        if let Some(v) = self.saved.get(&i) {
            let (name, artist) = if v.source == Source::YouTube {
                crate::lyrics::song_query(&v.title, &v.artist)
            } else {
                (v.title.as_str(), v.artist.as_str())
            };
            return (name.to_owned(), artist.to_owned());
        }
        let info = &self.metadata.rows[i];
        let file = title(&self.songs[i].0);
        let (artist, name) = file.split_once(" - ").unwrap_or(("", &file));
        let title = if info.title.is_empty() {
            name.to_owned()
        } else {
            info.title.clone()
        };
        let artist = if info.artist.is_empty() {
            artist.to_owned()
        } else {
            info.artist.clone()
        };
        (title, artist)
    }
    pub(super) fn like(&mut self, i: usize) {
        match self.db.toggle(self.songs[i].0.to_str().unwrap()) {
            Ok(()) => {
                self.songs[i].1 = !self.songs[i].1;
                self.reco.dirty = true;
            }
            Err(e) => self.error = e.to_string(),
        }
    }
    pub(crate) fn start_list(&mut self, i: usize, list: &[usize]) {
        if self.play(i) {
            let queue = if self.view == View::Picks {
                self.suggested_queue(i, list)
            } else {
                list.to_vec()
            };
            if let Some(song) = &mut self.download.saved_song {
                song.queue = Some((self.view, queue));
            } else {
                self.queue_origin = self.view;
                self.queue = queue;
            }
        }
    }
    pub(super) fn cover(&mut self, ui: &Ui, r: Rect, id: Option<usize>, round: u8) {
        let tex = id.and_then(|i| {
            if self.current == Some(i) {
                self.art.texture.clone()
            } else {
                self.pc
                    .thumbs
                    .as_mut()?
                    .get(i, &self.songs[i].0, self.saved.get(&i))
            }
        });
        if let Some(t) = tex {
            avatar(ui, &t, r, round);
        } else {
            box_fill(ui, r, round, tile(ui), C::TRANSPARENT);
            if r.width() != 56. {
                center(ui, r, "♪", 17., "medium", muted(ui));
            }
        }
    }
    pub(super) fn track_menu(&mut self, ui: &mut Ui, i: usize, queue: bool) {
        if self.current != Some(i) && ui.button("Phát tiếp theo").clicked() {
            crate::enqueue_next(&mut self.queue, self.current, i);
            ui.close();
        }
        if queue && self.current != Some(i) && ui.button("Bỏ khỏi hàng đợi").clicked() {
            self.queue.retain(|&v| v != i);
            ui.close();
        }
        if let View::Playlist(id) = self.view
            && !queue
            && ui.button("Bỏ khỏi playlist này").clicked()
        {
            self.change_membership(id, i, false);
            ui.close();
        }
        if ui.button("Thêm vào playlist…").clicked() {
            self.choose_playlist(Target::Song(i));
            ui.close();
        }
    }
    pub(super) fn rows(&mut self, ui: &mut Ui, ids: &[usize], queue: bool) {
        let height = self.prefs.height(queue);
        ui.spacing_mut().item_spacing.y = 3.;
        egui::ScrollArea::vertical()
            .id_salt(("tracks", queue))
            .show_rows(ui, height, ids.len(), |ui, range| {
                for n in range {
                    self.row(ui, ids, n, queue);
                }
            });
    }
    fn row(&mut self, ui: &mut Ui, ids: &[usize], n: usize, queue: bool) {
        let i = ids[n];
        let active = self.current == Some(i);
        let (r, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), self.prefs.height(queue)),
            Sense::hover(),
        );
        if !ui.is_rect_visible(r) {
            return;
        }
        let ui = &mut child(ui, r, &format!("row-{i}"));
        let w = r.width();
        let (name, artist) = self.song_name(i);
        let click = hit(ui, rect(r, 0., 0., w - 69., r.height()), &name);
        let hover = ui.rect_contains_pointer(r);
        if active || hover {
            box_fill(
                ui,
                r,
                12,
                if active { selection(ui) } else { line(ui) },
                if active {
                    accent(ui).gamma_multiply(0.36)
                } else {
                    C::TRANSPARENT
                },
            );
        }
        let size = (r.height() - 12.).min(56.);
        let cover = rect(
            r,
            if queue { 6. } else { 40. },
            (r.height() - size) * 0.5,
            size,
            size,
        );
        if !queue {
            let idx = if active {
                if self.audio.player.as_ref().is_some_and(|p| !p.is_paused()) {
                    "Ⅱ".into()
                } else {
                    "▶".into()
                }
            } else {
                (n + 1).to_string()
            };
            center(
                ui,
                rect(r, 6., 0., 35., r.height()),
                &idx,
                12.,
                "medium",
                if active { accent(ui) } else { muted(ui) },
            );
        }
        self.cover(ui, cover, Some(i), self.prefs.radius(size));
        let left = cover.right() - r.left() + 11.;
        let c = if active { accent(ui) } else { fg(ui) };
        text(
            ui,
            rect(r, left, r.height() / 2. - 21., w - left - 70., 22.),
            &name,
            14.,
            "bold",
            c,
        );
        text(
            ui,
            rect(r, left, r.height() / 2. + 2., w - left - 70., 19.),
            if artist.is_empty() {
                "Trong máy"
            } else {
                &artist
            },
            12.,
            "regular",
            muted(ui),
        );
        if click.on_hover_text(&name).clicked() {
            if active {
                self.toggle(ids);
            } else if queue {
                self.play(i);
            } else {
                self.start_list(i, ids);
            }
        }
        let liked = self.songs[i].1;
        if tool(
            ui,
            rect(r, w - 67., r.height() / 2. - 15., 29., 30.),
            None,
            if liked { "♥" } else { "♡" },
            "Yêu thích",
            liked,
        )
        .clicked()
        {
            self.like(i);
        }
        let more = tool(
            ui,
            rect(r, w - 35., r.height() / 2. - 15., 29., 30.),
            None,
            "···",
            "Tùy chọn bài hát",
            false,
        );
        egui::Popup::menu(&more).show(|ui| self.track_menu(ui, i, queue));
    }

    fn mood_picker(&mut self, ui: &mut Ui, a: Rect) {
        use crate::mood::Mood;
        let mut choice = self.listener.choice;
        let auto = if self.prefs.learn_mood {
            "Tự động"
        } else {
            "Tất cả"
        };
        let response = hit(ui, a, "Chọn tâm trạng");
        box_fill(
            ui,
            a,
            16,
            if response.hovered() {
                line(ui)
            } else {
                selection(ui)
            },
            C::TRANSPARENT,
        );
        center(
            ui,
            a,
            choice.map_or("Chọn tâm trạng", Mood::name),
            12.,
            "bold",
            accent(ui),
        );
        egui::Popup::menu(&response).show(|ui| {
            for m in std::iter::once(None).chain(Mood::ALL.into_iter().map(Some)) {
                if ui
                    .selectable_value(&mut choice, m, m.map_or(auto, Mood::name))
                    .clicked()
                {
                    ui.close();
                }
            }
        });
        if choice != self.listener.choice {
            self.listener.choice = choice;
            self.download.radio.invalidate();
            self.pc.genre = 0;
            self.refresh_picks();
        }
    }
    pub(super) fn home(&mut self, ui: &mut Ui) {
        let genres = [
            "Tất cả",
            "V-Pop",
            "Pop",
            "R&B",
            "Hip-Hop",
            "Rock",
            "Indie",
            "Lo-Fi",
            "Acoustic",
        ];
        let w = ui.available_width();
        let (head, _) = ui.allocate_exact_size(vec2(w, 37.), Sense::hover());
        text(
            ui,
            rect(head, 0., 0., w - 222., 37.),
            "Khám phá",
            25.,
            "extra",
            fg(ui),
        );
        self.mood_picker(ui, rect(head, w - 218., 3., 125., 31.));
        let refresh = pill(ui, rect(head, w - 86., 3., 86., 31.), "Làm mới", false);
        egui::ScrollArea::horizontal()
            .id_salt("genres")
            .max_height(34.)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = if w < 620. { 3. } else { 6. };
                    for (i, label) in genres.iter().enumerate() {
                        let width = ui
                            .painter()
                            .layout_no_wrap(label.to_string(), font(12.5, "bold"), fg(ui))
                            .size()
                            .x
                            + if w < 620. { 15. } else { 21. };
                        let (r, _) = ui.allocate_exact_size(vec2(width, 30.), Sense::hover());
                        let res = hit(ui, r, label);
                        if res.clicked() {
                            self.pc.genre = i;
                        }
                        let selected = i == self.pc.genre;
                        if selected || res.hovered() {
                            ui.painter().rect_filled(
                                r,
                                15,
                                if selected { fg(ui) } else { tile(ui) },
                            );
                        }
                        center(
                            ui,
                            r,
                            label,
                            12.5,
                            "bold",
                            if selected {
                                if ui.visuals().dark_mode {
                                    C::from_gray(24)
                                } else {
                                    C::WHITE
                                }
                            } else {
                                muted(ui)
                            },
                        );
                    }
                });
            });
        ui.add_space(5.);
        let genre = if self.pc.genre == 0 {
            self.listener.choice.map_or(genres[0], |m| m.mixes()[0])
        } else {
            genres[self.pc.genre]
        };
        self.home.personalize(
            &self.reco.profile,
            self.listener.choice,
            self.prefs.discovery,
        );
        if refresh {
            self.home.refresh(ui.ctx(), genre, self.prefs.learn_mood);
        }
        if !self.smoke || std::env::args_os().any(|a| a == "--home") {
            self.home
                .update(ui.ctx(), &self.db, genre, self.prefs.learn_mood);
        }
        egui::ScrollArea::vertical()
            .id_salt("discover")
            .show(ui, |ui| {
                let w = ui.available_width();
                self.home_cards(ui);
                ui.add_space(10.);
                let (title, _) = ui.allocate_exact_size(vec2(w, 34.), Sense::hover());
                text(
                    ui,
                    title,
                    if self.picks.is_empty() {
                        "Bắt đầu nghe nhạc"
                    } else {
                        "Từ thư viện của bạn"
                    },
                    16.,
                    "bold",
                    fg(ui),
                );
                if self.picks.is_empty() {
                    let (r, _) = ui.allocate_exact_size(vec2(w, 81.), Sense::hover());
                    box_fill(ui, r, 15, tile(ui), line(ui));
                    image(
                        ui,
                        rect(r, 13., 15., 48., 50.),
                        &icons::IMPORT,
                        24.,
                        accent(ui),
                    );
                    text(
                        ui,
                        rect(r, 68., 14., w - 232., 23.),
                        "Thêm nhạc vào thư viện",
                        14.,
                        "bold",
                        fg(ui),
                    );
                    text(
                        ui,
                        rect(r, 68., 38., w - 232., 25.),
                        "Kéo thả tệp vào đây hoặc chọn nhạc từ máy.",
                        12.,
                        "regular",
                        muted(ui),
                    );
                    if button(ui, rect(r, w - 148., 23., 132., 34.), "+ Thêm nhạc") {
                        self.choose_files();
                    }
                } else {
                    let ids = self.picks.clone();
                    for n in 0..ids.len() {
                        self.row(ui, &ids, n, false);
                    }
                }
            });
    }
    fn home_cards(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        let h = (w * 0.245).clamp(if w < 620. { 184. } else { 173. }, 250.);
        let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        let n = self.home.rows.len();
        let i = self.home.featured;
        let narrow = w < 620.;
        let pad = (h * 0.105).clamp(16., 26.);
        let side = (h - 2. * pad).min(((w - 3. * pad - 240.) / 1.46).max(70.));
        let art = Rect::from_center_size(
            r.right_center() - vec2(pad + side * 0.96, 0.),
            Vec2::splat(side),
        );
        let width = art.left() - r.left() - pad * 2.;
        let tint = self.home.tint().unwrap_or(C::from_rgb(250, 76, 120));
        record_sleeve(ui, r, art, tint);
        if n == 0 {
            let status = if self.home.status.is_empty() {
                "Đang chọn bài cho bạn…"
            } else {
                &self.home.status
            };
            text(
                ui,
                rect(r, pad, h * 0.5 - 36., width, 40.),
                status,
                if narrow { 16. } else { 22. },
                "bold",
                C::WHITE,
            );
            let local = !self.picks.is_empty();
            let b = rect(r, pad, h * 0.5 + 10., 142., 32.);
            let label = if local {
                "Phát từ thư viện"
            } else {
                "Tìm bài hát"
            };
            box_fill(ui, b, 18, C::WHITE, C::TRANSPARENT);
            center(ui, b, label, 13., "bold", C::BLACK);
            if hit(ui, b, label).clicked() {
                if local {
                    self.start_list(self.picks[0], &self.picks.clone());
                } else {
                    self.navigate(View::Youtube);
                }
            }
            return;
        }
        let v = &self.home.rows[i];
        let (name, artist) = crate::lyrics::song_query(&v.title, &v.artist);
        let mut selected = None;
        let heading = rect(r, pad, pad - 4., width, 17.);
        for (k, height) in [5., 11., 15., 8., 12., 5.].into_iter().enumerate() {
            ui.painter().rect_filled(
                Rect::from_center_size(
                    heading.left_center() + vec2(k as f32 * 4. + 1., 0.),
                    vec2(2.4, height),
                ),
                2,
                C::WHITE,
            );
        }
        text(
            ui,
            heading.translate(vec2(32., 0.)),
            "NỔI BẬT HÔM NAY",
            10.5,
            "bold",
            C::from_white_alpha(225),
        );
        if n > 1 && width > 230. {
            let end = heading.right_center();
            if width > 291. {
                center(
                    ui,
                    Rect::from_center_size(end - vec2(98., 0.), vec2(64., 22.)),
                    &format!("{:02}  /  {n:02}", i + 1),
                    11.5,
                    "medium",
                    C::from_white_alpha(215),
                );
            }
            for (offset, dir, tip, next) in [
                (48., -1., "Bài nổi bật précédent", (i + n - 1) % n),
                (14., 1., "Bài nổi bật tiếp theo", (i + 1) % n),
            ] {
                let c = end - vec2(offset, 0.);
                let res = hit(ui, Rect::from_center_size(c, Vec2::splat(27.)), tip);
                ui.painter().circle_filled(
                    c,
                    13.,
                    C::from_white_alpha(if res.hovered() { 70 } else { 32 }),
                );
                ui.painter().add(egui::Shape::line(
                    vec![
                        c + vec2(-dir * 2., -4.),
                        c + vec2(dir * 2., 0.),
                        c + vec2(-dir * 2., 4.),
                    ],
                    Stroke::new(1.7_f32, C::WHITE),
                ));
                if res.on_hover_text(tip).clicked() {
                    self.home.featured = next;
                }
            }
        }
        let play = rect(r, pad, h - pad - 33., 112., 33.);
        let title_area = Rect::from_min_max(
            heading.left_bottom() + vec2(0., 4.),
            pos2(heading.right(), play.top() - 6.),
        );
        let mut job = egui::text::LayoutJob::simple(
            label_text(ui, name, &font(24., "extra")),
            font((h * 0.128).min(width / 10.), "extra"),
            C::WHITE,
            width,
        );
        job.wrap.max_rows = 2;
        job.wrap.overflow_character = Some('…');
        let galley = ui.painter().layout_job(job);
        let y = title_area.center().y - (galley.size().y + 22.) * 0.5;
        let line_y = y + galley.size().y;
        ui.painter()
            .galley(pos2(title_area.left(), y), galley, C::WHITE);
        text(
            ui,
            Rect::from_min_size(pos2(title_area.left(), line_y), vec2(width, 22.)),
            &format!("{artist}   ·   {}", v.duration),
            13.,
            "medium",
            C::from_white_alpha(215),
        );
        if let Some(tex) = self.home.image(i) {
            avatar(ui, tex, art, 8);
        } else {
            center(ui, art, "♪", 36., "bold", C::WHITE);
        }
        let p = hit(ui, play, "Phát ngay");
        box_fill(
            ui,
            play,
            18,
            if p.hovered() {
                C::from_gray(230)
            } else {
                C::WHITE
            },
            C::TRANSPARENT,
        );
        let c = play.left_center() + vec2(21., 0.);
        ui.painter().add(egui::Shape::convex_polygon(
            vec![c + vec2(-4., -6.), c + vec2(6., 0.), c + vec2(-4., 6.)],
            C::BLACK,
            Stroke::NONE,
        ));
        center(
            ui,
            play.translate(vec2(8., 0.)),
            "Phát ngay",
            13.,
            "bold",
            C::BLACK,
        );
        if p.clicked()
            || hit(ui, title_area, "Phát bài nổi bật")
                .on_hover_text(&v.title)
                .clicked()
            || hit(ui, art, "Phát ảnh bìa").clicked()
        {
            selected = Some(i);
        }
        let shuffle = play.translate(vec2(121., 0.));
        let s = hit(ui, shuffle, "Trộn bài");
        box_fill(
            ui,
            shuffle,
            18,
            C::from_white_alpha(if s.hovered() { 50 } else { 20 }),
            C::from_white_alpha(75),
        );
        image(
            ui,
            rect(shuffle, 15., 8., 18., 17.),
            &icons::SHUFFLE,
            15.,
            C::WHITE,
        );
        center(
            ui,
            shuffle.translate(vec2(10., 0.)),
            "Trộn bài",
            13.,
            "bold",
            C::WHITE,
        );
        if s.clicked() {
            use std::hash::{BuildHasher, RandomState};
            let mut rows = self.home.rows.clone();
            if v.is_vpop() {
                rows.retain(crate::youtube::Video::is_vpop);
            }
            let random = RandomState::new();
            rows.sort_by_cached_key(|v| random.hash_one(&v.id));
            self.download
                .play_list(ui.ctx().clone(), rows[0].clone(), &rows);
        }
        ui.add_space(7.);
        let (title, _) = ui.allocate_exact_size(vec2(w, 37.), Sense::hover());
        let label = if self.pc.genre == 0
            && let Some(m) = self
                .listener
                .choice
                .or_else(|| self.reco.profile.inferred_mood())
                .or_else(|| self.listener.suggestion())
        {
            format!("Dành cho bạn  ·  {}", m.name())
        } else {
            "Dành cho bạn".to_string()
        };
        text(
            ui,
            rect(title, 0., 0., w, 37.),
            &label,
            19.,
            "extra",
            fg(ui),
        );
        if !self.home.status.is_empty() {
            ui.weak(&self.home.status);
        }
        let cols = ((w + 15.) / 168.).floor().clamp(3., 7.) as usize;
        let order = (1..n).map(|k| (i + k) % n).collect::<Vec<_>>();
        let (first, rest) = order.split_at(order.len().min(cols));
        if let Some(index) = self.cover_grid(ui, first, cols) {
            selected = Some(index);
        }
        // Keep the large covers in complete rows. The compact list adapts to the remainder.
        let quick = if rest.len() >= cols + 4 {
            4 + (rest.len() - 4) % cols
        } else {
            rest.len()
        };
        let (shortcuts, extra) = rest.split_at(quick);
        if !shortcuts.is_empty() {
            section_title(ui, "Nghe nhanh");
            if let Some(id) = self.quick_tracks(ui, shortcuts, false) {
                selected = Some(id);
            }
        }
        if !extra.is_empty() {
            section_title(ui, "Khám phá thêm");
            if let Some(index) = self.cover_grid(ui, extra, cols) {
                selected = Some(index);
            }
        }
        if self.prefs.learn_mood
            && self.pc.genre == 0
            && self.listener.choice.is_none()
            && !self.home.recent.is_empty()
        {
            section_title(ui, "Nghe lại");
            let recent = (0..self.home.recent.len().min(4)).collect::<Vec<_>>();
            if let Some(index) = self.quick_tracks(ui, &recent, true) {
                let v = self.home.recent[index].clone();
                self.download
                    .play_list(ui.ctx().clone(), v, &self.home.recent);
            }
        }
        if let Some(index) = selected {
            self.download.play_list(
                ui.ctx().clone(),
                self.home.rows[index].clone(),
                &self.home.rows,
            );
        }
    }
    fn quick_tracks(&self, ui: &mut Ui, ids: &[usize], replay: bool) -> Option<usize> {
        let w = ui.available_width();
        let cols = if w >= 1070. && !replay {
            3
        } else if w >= 590. {
            2
        } else {
            1
        };
        let mut picked = None;
        for (row_index, row) in ids.chunks(cols).enumerate() {
            let (shelf, _) = ui.allocate_exact_size(vec2(w, 62.), Sense::hover());
            if !ui.is_rect_visible(shelf) {
                continue;
            }
            let width = (w + 12.) / row.len() as f32 - 12.;
            for (col, &id) in row.iter().enumerate() {
                let item = if replay {
                    &self.home.recent[id]
                } else {
                    &self.home.rows[id]
                };
                let card = rect(shelf, col as f32 * (width + 12.), 0., width, 59.);
                let res = hit(ui, card, &format!("quick-{replay}-{}", item.id));
                box_fill(
                    ui,
                    card,
                    11,
                    if res.hovered() {
                        selection(ui)
                    } else {
                        tile(ui)
                    },
                    line(ui),
                );
                let cover = rect(card, 7., 7., 45., 45.);
                let texture = if replay {
                    self.home.replay_image(id)
                } else {
                    self.home.image(id)
                };
                if let Some(tex) = texture {
                    avatar(ui, tex, cover, 7);
                } else {
                    center(ui, cover, "♪", 19., "bold", muted(ui));
                }
                let (name, artist) = crate::lyrics::song_query(&item.title, &item.artist);
                let tint = if res.hovered() { accent(ui) } else { fg(ui) };
                text(
                    ui,
                    rect(card, 64., 8., width - 121., 22.),
                    name,
                    13.5,
                    "bold",
                    tint,
                );
                text(
                    ui,
                    rect(card, 64., 30., width - 121., 19.),
                    artist,
                    11.5,
                    "medium",
                    muted(ui),
                );
                let end = rect(card, width - 55., 0., 50., 59.);
                if item.duration.is_empty() {
                    center(
                        ui,
                        end,
                        &format!("{:02}", row_index * cols + col + 1),
                        12.,
                        "medium",
                        muted(ui),
                    );
                } else {
                    center(ui, end, &item.duration, 12., "medium", muted(ui));
                }
                if res.on_hover_text(&item.title).clicked() {
                    picked = Some(id);
                }
            }
        }
        picked
    }
    fn cover_grid(&self, ui: &mut Ui, order: &[usize], cols: usize) -> Option<usize> {
        let w = ui.available_width();
        let side = ((w + 15.) / cols.min(order.len().max(1)) as f32 - 15.).min(232.);
        let mut selected = None;
        for row in order.chunks(cols) {
            let (shelf, _) = ui.allocate_exact_size(vec2(w, side + 59.), Sense::hover());
            if !ui.is_rect_visible(shelf) {
                continue;
            }
            for (col, &id) in row.iter().enumerate() {
                let item = &self.home.rows[id];
                let card = rect(shelf, col as f32 * (side + 15.), 0., side, side + 50.);
                let res = hit(ui, card, &item.id);
                let cover = rect(card, 0., 0., side, side);
                if let Some(tex) = self.home.image(id) {
                    avatar(ui, tex, cover, 11);
                } else {
                    box_fill(ui, cover, 11, tile(ui), line(ui));
                    center(ui, cover, "♪", 32., "bold", accent(ui));
                }
                let badge = rect(card, side - 49., side - 26., 42., 19.);
                box_fill(ui, badge, 6, C::from_black_alpha(175), C::TRANSPARENT);
                center(ui, badge, &item.duration, 11., "bold", C::WHITE);
                let (name, artist) = crate::lyrics::song_query(&item.title, &item.artist);
                text(
                    ui,
                    rect(card, 0., side + 6., side, 20.),
                    name,
                    14.,
                    "bold",
                    if res.hovered() { accent(ui) } else { fg(ui) },
                );
                text(
                    ui,
                    rect(card, 0., side + 26., side, 18.),
                    artist,
                    12.,
                    "medium",
                    muted(ui),
                );
                if res.on_hover_text(&item.title).clicked() {
                    selected = Some(id);
                }
            }
        }
        selected
    }
}
fn section_title(ui: &mut Ui, label: &str) {
    ui.add_space(8.);
    let (title, _) = ui.allocate_exact_size(vec2(ui.available_width(), 37.), Sense::hover());
    text(ui, title, label, 19., "extra", fg(ui));
}
// Draw the sleeve gradient with a rounded perimeter, keeping the record behind the artwork.
fn record_sleeve(ui: &Ui, r: Rect, art: Rect, tint: C) {
    if !ui.is_rect_visible(r) {
        return;
    }
    let p = ui.painter();
    let mut mesh = egui::Mesh::default();
    let shade = |t: f32| {
        C::from_rgb(
            (16. + t * tint.r() as f32) as u8,
            (10. + t * tint.g() as f32) as u8,
            (30. + t * tint.b() as f32) as u8,
        )
    };
    mesh.colored_vertex(r.center(), shade(0.35));
    let radius = 18.;
    let corners = r.shrink(radius);
    for (j, c) in [
        corners.right_bottom(),
        corners.left_bottom(),
        corners.left_top(),
        corners.right_top(),
    ]
    .into_iter()
    .enumerate()
    {
        for i in 0..=8 {
            let pos =
                c + Vec2::angled((j as f32 + i as f32 / 8.) * std::f32::consts::FRAC_PI_2) * radius;
            let x = (pos.x - r.left()) / r.width();
            let y = (pos.y - r.top()) / r.height();
            mesh.colored_vertex(pos, shade(0.08 + 0.75 * x + 0.14 * (1. - y)));
        }
    }
    for i in 1..=36 {
        mesh.add_triangle(0, i, i % 36 + 1);
    }
    p.add(mesh);
    let c = art.center() + vec2(art.width() * 0.46, 0.);
    let radius = art.width() * 0.48;
    let clip = p.with_clip_rect(r.shrink2(vec2(20., 0.)).intersect(ui.clip_rect()));
    for i in 0..16 {
        clip.circle_stroke(
            c,
            radius * (1.12 + i as f32 * 0.115),
            Stroke::new(0.8_f32, C::from_white_alpha(26 - i)),
        );
    }
    p.circle_filled(c, radius, C::from_rgb(19, 16, 24));
    for k in 0..20 {
        p.circle_stroke(
            c,
            radius * (0.37 + 0.03 * k as f32),
            Stroke::new(0.9_f32, C::from_white_alpha(27)),
        );
    }
    p.circle_filled(c, radius * 0.34, tint);
    p.circle_filled(c, radius * 0.045, C::from_gray(20));
    for k in 0..8 {
        p.rect_filled(
            art.translate(vec2(0., 4.)).expand(k as f32),
            8 + k,
            C::from_black_alpha(14),
        );
    }
    box_fill(ui, art, 8, shade(0.55), C::from_white_alpha(56));
}
