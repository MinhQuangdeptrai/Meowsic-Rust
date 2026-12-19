use super::*;

impl Meowsic {
    pub(super) fn playlist_grid(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        let (head, _) = ui.allocate_exact_size(vec2(w, 48.), Sense::hover());
        text(
            ui,
            rect(head, 0., 0., w - 147., 39.),
            "Playlist",
            22.,
            "extra",
            fg(ui),
        );
        if button(
            ui,
            rect(head, w - 144., 2., 144., 34.),
            "+ Tạo playlist mới",
        ) {
            self.open_editor(Editor::Create(None));
        }
        divider(ui, head, 47.);
        if self.playlists.is_empty() {
            self.empty(ui,"♪","Bạn chưa có playlist nào. Tạo playlist để gom các bài hát yêu thích và sắp xếp theo ý muốn.");
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("playlist-grid")
            .show(ui, |ui| {
                let target = (ui.available_height() - 59.).clamp(144., 220.);
                let cols = ((w + 14.) / (target + 14.)).floor().max(1.) as usize;
                let side = ((w + 14.) / cols as f32 - 14.).min(target);
                for start in (0..self.playlists.len()).step_by(cols) {
                    let (row, _) = ui.allocate_exact_size(vec2(w, side + 64.), Sense::hover());
                    if !ui.is_rect_visible(row) {
                        continue;
                    }
                    for n in start..(start + cols).min(self.playlists.len()) {
                        let (id, name) = self.playlists[n].clone();
                        let card =
                            rect(row, (n - start) as f32 * (side + 14.), 5., side, side + 48.);
                        let res = hit(ui, card, &name);
                        box_fill(
                            ui,
                            card,
                            16,
                            if res.hovered() {
                                line(ui)
                            } else {
                                C::from_white_alpha(10)
                            },
                            line(ui),
                        );
                        let art = rect(card, 12., 12., side - 24., side - 24.);
                        let first = *self.pc.playlist_first.entry(id).or_insert_with(|| {
                            self.db.members(id).ok().and_then(|v| v.first().copied())
                        });
                        self.cover(ui, art, first, 12);
                        text(
                            ui,
                            rect(card, 12., side - 4., side - 24., 21.),
                            &name,
                            14.,
                            "bold",
                            fg(ui),
                        );
                        let count = self
                            .pc
                            .playlist_counts
                            .entry(id)
                            .or_insert_with(|| self.db.member_count(id).unwrap_or(0));
                        text(
                            ui,
                            rect(card, 12., side + 18., side - 24., 17.),
                            &format!("{count} bài hát"),
                            12.,
                            "regular",
                            muted(ui),
                        );
                        if res.clicked() {
                            self.navigate(View::Playlist(id));
                        }
                    }
                }
            });
    }
    fn empty(&self, ui: &mut Ui, icon: &str, message: &str) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.35 - 38.).max(4.));
            ui.label(egui::RichText::new(icon).size(36.).color(accent(ui)));
            ui.weak(message);
        });
    }
    pub(super) fn library_page(&mut self, ui: &mut Ui) {
        if self.view == View::Queue && self.online_rows(ui) {
            return;
        }
        let rows = self.local_rows();
        let w = ui.available_width();
        let count = rows.len();
        let mut play_controls = true;
        let mut action_x = 0.;
        let mut action_y = 0.;
        let (head, _) = ui.allocate_exact_size(
            vec2(
                w,
                match self.view {
                    View::History => 135.,
                    View::Playlist(_) => 118.,
                    View::Library => 91.,
                    _ => 49.,
                },
            ),
            Sense::hover(),
        );
        match self.view {
            View::History => {
                box_fill(ui, head, 20, selection(ui), line(ui));
                avatar(
                    ui,
                    self.pc.avatar.as_ref().unwrap(),
                    rect(head, 17., 15., 67., 67.),
                    34,
                );
                text(
                    ui,
                    rect(head, 100., 19., w - 151., 28.),
                    &self.prefs.name,
                    20.,
                    "extra",
                    fg(ui),
                );
                text(
                    ui,
                    rect(head, 100., 49., w - 122., 21.),
                    "Chế độ Khách · Dữ liệu trên máy",
                    12.5,
                    "regular",
                    muted(ui),
                );
                if tool(
                    ui,
                    rect(head, w - 48., 17., 32., 32.),
                    Some(&icons::SETTINGS),
                    "",
                    "Cài đặt Meowsic",
                    false,
                )
                .clicked()
                {
                    self.navigate(View::Settings);
                }
                let likes = self.songs.iter().filter(|s| s.1).count();
                for (i, (n, label, view)) in [
                    (self.playlists.len(), "Playlist", View::Playlists),
                    (likes, "Yêu thích", View::Favourites),
                    (
                        self.songs.len() - self.saved.len(),
                        "Trong máy",
                        View::Library,
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    let stat = rect(head, w * i as f32 / 3., 86., w / 3., 42.);
                    center(
                        ui,
                        rect(stat, 0., 0., stat.width(), 20.),
                        &n.to_string(),
                        16.,
                        "extra",
                        fg(ui),
                    );
                    center(
                        ui,
                        rect(stat, 0., 21., stat.width(), 16.),
                        label,
                        11.5,
                        "medium",
                        muted(ui),
                    );
                    if hit(ui, stat, label).clicked() {
                        self.navigate(view);
                    }
                }
                ui.label(egui::RichText::new(format!("Lịch sử ({count})")).font(font(15., "bold")));
                play_controls = false;
            }
            View::Library => {
                box_fill(ui, head, 18, selection(ui), line(ui));
                text(
                    ui,
                    rect(head, 16., 10., w - 153., 26.),
                    "Thư viện",
                    17.,
                    "extra",
                    fg(ui),
                );
                text(
                    ui,
                    rect(head, 16., 37., w - 164., 21.),
                    &format!("{count} bài trong máy"),
                    12.5,
                    "regular",
                    muted(ui),
                );
                if button(ui, rect(head, w - 138., 12., 123., 32.), "+ Thêm nhạc") {
                    self.choose_files();
                }
                if pill(
                    ui,
                    rect(head, w - 138., 50., 123., 29.),
                    "Thêm từ link",
                    false,
                ) {
                    self.pc.link = true;
                }
                text(
                    ui,
                    rect(head, 16., 60., w - 164., 19.),
                    "MP3 · FLAC · M4A · WAV · OGG",
                    11.5,
                    "medium",
                    muted(ui),
                );
                play_controls = false;
            }
            View::Playlist(id) => {
                if tool(
                    ui,
                    rect(head, 0., 39., 30., 32.),
                    None,
                    "←",
                    "Quay lại",
                    false,
                )
                .clicked()
                {
                    self.navigate(View::Playlists);
                    return;
                }
                let cover = rect(head, 37., 5., 100., 100.);
                self.cover(ui, cover, self.members.first().copied(), 12);
                let name = self
                    .playlists
                    .iter()
                    .find(|p| p.0 == id)
                    .map_or("Playlist", |p| p.1.as_str());
                text(
                    ui,
                    rect(head, 151., 3., w - 192., 32.),
                    name,
                    23.,
                    "extra",
                    fg(ui),
                );
                text(
                    ui,
                    rect(head, 151., 39., w - 151., 21.),
                    &format!("{count} bài hát"),
                    13.,
                    "regular",
                    muted(ui),
                );
                let options = tool(
                    ui,
                    rect(head, w - 36., 3., 34., 32.),
                    None,
                    "···",
                    "Quản lý playlist",
                    false,
                );
                egui::Popup::menu(&options).show(|ui| {
                    if ui.button("Đổi tên").clicked() {
                        self.open_editor(Editor::Rename(id));
                        ui.close();
                    }
                    if ui.button("Xóa playlist…").clicked() {
                        self.open_editor(Editor::Delete(id));
                        ui.close();
                    }
                });
                action_x = 151.;
                action_y = 70.;
                if self.members.is_empty()
                    && button(ui, rect(head, action_x, action_y, 130., 32.), "Tìm bài hát")
                {
                    self.navigate(View::Youtube);
                    return;
                }
            }
            _ => {
                let name = if self.view == View::Favourites {
                    "Yêu thích"
                } else {
                    "Hàng đợi"
                };
                text(
                    ui,
                    rect(head, 0., 0., w - 218., 38.),
                    &format!("{name} ({count})"),
                    22.,
                    "extra",
                    fg(ui),
                );
                action_x = w - 214.;
                action_y = 3.;
                divider(ui, head, 47.);
            }
        }
        if play_controls && !rows.is_empty() {
            if button(ui, rect(head, action_x, action_y, 110., 32.), "Phát tất cả") {
                self.start_list(rows[0], &rows);
            }
            if pill(
                ui,
                rect(head, action_x + 117., action_y, 96., 32.),
                "Trộn phát",
                false,
            ) {
                let mut shuffled = rows.clone();
                crate::shuffle(&mut shuffled, None);
                self.start_list(shuffled[0], &shuffled);
            }
        }
        if rows.is_empty() {
            let (icon, msg) = match self.view {
                View::Favourites => (
                    "♥",
                    "Chưa có bài hát yêu thích nào. Bấm biểu tượng ♥ ở bài hát bất kỳ để lưu lại.",
                ),
                View::Playlist(_) => (
                    "♪",
                    "Bấm + cạnh bài đang phát hoặc ··· cạnh bài trong thư viện để thêm vào playlist.",
                ),
                View::Library => ("↓", "Kéo thả tệp nhạc vào cửa sổ này để thêm vào thư viện."),
                _ => ("♪", "Chưa có bài hát."),
            };
            self.empty(
                ui,
                icon,
                if self.query.is_empty() {
                    msg
                } else {
                    "Không có kết quả phù hợp."
                },
            );
        } else {
            self.rows(ui, &rows, self.view == View::Queue);
        }
    }
}
