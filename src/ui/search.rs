use super::*;
use crate::{online::Order, youtube::Video};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Action {
    Play,
    All,
    Download,
    Playlist,
    Radio,
    Queue,
    Like,
    Share,
}

const ACTIONS: [Action; 6] = [
    Action::Download,
    Action::Playlist,
    Action::Radio,
    Action::Queue,
    Action::Like,
    Action::Share,
];

pub(crate) struct Row<'a> {
    pub index: usize,
    pub video: &'a Video,
    pub selected: bool,
    pub liked: bool,
    pub downloading: bool,
    pub cover: Option<&'a egui::TextureHandle>,
}

pub(crate) fn heading(ui: &mut Ui, query: &str, count: usize, has_more: bool) -> (bool, bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::hover());
    let label = if r.width() < 630. {
        format!("Kết quả ({count})")
    } else {
        format!("Kết quả tìm kiếm cho “{query}” ({count})")
    };
    let more = has_more
        && pill(
            ui,
            rect(r, r.width() - 212., 5., 82., 30.),
            "Xem thêm",
            false,
        );
    text(
        ui,
        rect(
            r,
            0.,
            0.,
            r.width() - if has_more { 224. } else { 134. },
            40.,
        ),
        &label,
        if r.width() < 630. { 18. } else { 21. },
        "extra",
        fg(ui),
    );
    let play = rect(r, r.width() - 122., 4., 122., 32.);
    let res = hit(ui, play, "Phát tất cả")
        .on_hover_text("Phát lần lượt các bài dưới 6 phút trong kết quả đã tải");
    box_fill(
        ui,
        play,
        16,
        if res.hovered() {
            selection(ui)
        } else {
            tile(ui)
        },
        line(ui),
    );
    let c = play.left_center() + vec2(18., 0.);
    ui.painter().add(egui::Shape::convex_polygon(
        vec![c + vec2(-3.5, -5.), c + vec2(5., 0.), c + vec2(-3.5, 5.)],
        fg(ui),
        Stroke::NONE,
    ));
    center(
        ui,
        play.translate(vec2(8., 0.)),
        "Phát tất cả",
        12.5,
        "bold",
        fg(ui),
    );
    (res.clicked(), more)
}

fn action_button(ui: &Ui, b: Rect, action: Action, row: &Row<'_>) -> bool {
    let tip = match action {
        Action::Download if row.downloading => "Đang tải · Bấm để hủy",
        Action::Download => "Tải nhạc về máy",
        Action::Playlist => "Thêm vào playlist",
        Action::Radio if row.video.source == Source::TikTok => {
            "Tìm bài tương tự trên YouTube từ TikTok"
        }
        Action::Radio => "Mở radio tương tự bài này",
        Action::Queue => "Thêm vào hàng đợi",
        Action::Like if row.liked => "Bỏ yêu thích",
        Action::Like => "Yêu thích",
        Action::Share => "Sao chép liên kết bài hát",
        _ => unreachable!(),
    };
    let res = ui
        .interact(
            b,
            ui.id().with(("result-action", row.index, action as u8)),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip);
    res.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    let active =
        action == Action::Like && row.liked || action == Action::Download && row.downloading;
    let color = if active {
        accent(ui)
    } else if res.hovered() {
        fg(ui)
    } else {
        muted(ui)
    };
    let p = ui.painter();
    if res.hovered() {
        p.rect_filled(b.shrink(1.), 9, line(ui));
    }
    let c = b.center();
    let pen = Stroke::new(1.45_f32, color);
    let segment = |x, y, u, v| {
        p.line_segment([c + vec2(x, y), c + vec2(u, v)], pen);
    };
    match action {
        Action::Download if row.downloading => {
            p.rect_filled(Rect::from_center_size(c, vec2(9., 9.)), 2, color);
        }
        Action::Download => {
            segment(0., -7., 0., 3.);
            segment(-4., -1., 0., 3.);
            segment(4., -1., 0., 3.);
            segment(-6., 6., 6., 6.);
        }
        Action::Playlist => center(ui, b, "+", 18., "medium", color),
        Action::Radio => {
            p.circle_stroke(c, 6.3, pen);
            p.circle_stroke(c, 3.2, pen);
        }
        Action::Queue => {
            for y in [-4.5, 0., 4.5] {
                segment(-6., y, 6., y);
            }
        }
        Action::Like => center(
            ui,
            b,
            if row.liked { "♥" } else { "♡" },
            16.,
            "medium",
            color,
        ),
        Action::Share => {
            segment(-5., 5., 5., -5.);
            segment(-3., -5., 5., -5.);
            segment(5., -5., 5., 3.);
        }
        _ => unreachable!(),
    }
    res.clicked()
}

pub(crate) fn row(ui: &mut Ui, r: Rect, item: Row<'_>) -> Option<Action> {
    let v = item.video;
    let w = r.width();
    let tight = w < 630.;
    let step = if tight {
        26.
    } else if w < 840. {
        29.
    } else {
        33.
    };
    let actions = w - step * ACTIONS.len() as f32 - 3.;
    let play = rect(r, 0., 0., actions, r.height());
    let res = ui
        .interact(
            play,
            ui.id().with(("play-result", item.index)),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("Phát trong Meowsic · {}", v.title));
    if item.selected || ui.rect_contains_pointer(r) {
        ui.painter().rect_filled(
            r,
            10,
            if item.selected {
                selection(ui)
            } else {
                tile(ui)
            },
        );
    }
    let offset = if tight { 5. } else { 38. };
    if !tight {
        center(
            ui,
            rect(r, 0., 0., 36., 64.),
            &(item.index + 1).to_string(),
            12.,
            "medium",
            muted(ui),
        );
    }
    let cover = rect(r, offset, 8., 48., 48.);
    if let Some(tex) = item.cover {
        avatar(ui, tex, cover, 7);
    } else {
        box_fill(ui, cover, 7, tile(ui), line(ui));
        center(ui, cover, "♪", 17., "medium", muted(ui));
    }
    let x = offset + 60.;
    let title_width = actions - x - if tight { 6. } else { 60. };
    text(
        ui,
        rect(r, x, 9., title_width, 23.),
        &v.title,
        14.,
        "bold",
        if item.selected { accent(ui) } else { fg(ui) },
    );
    let (source, color, width) = match v.source {
        Source::YouTube => ("YouTube", C::from_rgb(246, 76, 77), 56.),
        Source::SoundCloud => ("SoundCloud", C::from_rgb(248, 128, 56), 79.),
        Source::TikTok => ("TikTok", C::from_rgb(57, 194, 197), 44.),
    };
    let mark = rect(r, x, 38., 13., 10.);
    match v.source {
        Source::YouTube => {
            ui.painter().rect_filled(mark, 3, color);
            let c = mark.center();
            ui.painter().add(egui::Shape::convex_polygon(
                vec![c + vec2(-1.5, -2.7), c + vec2(2.7, 0.), c + vec2(-1.5, 2.7)],
                C::WHITE,
                Stroke::NONE,
            ));
        }
        Source::SoundCloud => {
            for (i, h) in [3., 6., 5., 9., 10., 8., 5.].iter().enumerate() {
                ui.painter().rect_filled(
                    Rect::from_min_size(pos2(x + i as f32 * 2., mark.bottom() - h), vec2(1.5, *h)),
                    1,
                    color,
                );
            }
        }
        Source::TikTok => center(ui, mark, "♪", 14., "bold", color),
    }
    text(
        ui,
        rect(r, x + 17., 33., width, 20.),
        source,
        11.5,
        "medium",
        if ui.visuals().dark_mode {
            color
        } else {
            fg(ui)
        },
    );
    let right = actions - 55.;
    text(
        ui,
        rect(r, x + 17. + width, 33., right - x - width - 18., 20.),
        &v.artist,
        12.,
        "regular",
        muted(ui),
    );
    center(
        ui,
        rect(r, right, if tight { 33. } else { 22. }, 52., 20.),
        &v.duration,
        11.5,
        "medium",
        muted(ui),
    );
    let mut choice = res.clicked().then_some(Action::Play);
    for (n, action) in ACTIONS.iter().enumerate() {
        let b = rect(r, actions + n as f32 * step, 15., step, 34.);
        if action_button(ui, b, *action, &item) {
            choice = Some(*action);
        }
    }
    choice
}

impl Meowsic {
    pub(super) fn result_action(&mut self, action: Action, v: Video) {
        if matches!(
            action,
            Action::Play | Action::Radio | Action::All | Action::Queue
        ) && self.download.saving()
        {
            return self.notify("Hãy chờ tải tệp xong.".into());
        }
        match action {
            Action::Play => self
                .youtube
                .play(self.context.clone(), &mut self.download, v),
            Action::All => {
                let list = self.youtube.short_results();
                if list.is_empty() {
                    return self.notify("Chưa có bài dưới 6 phút để phát liên tiếp.".into());
                }
                self.notify(format!("Phát {} bài theo thứ tự tìm kiếm", list.len()));
                self.download
                    .start_order(self.context.clone(), list, Order::Results);
            }
            Action::Playlist => self.choose_playlist(Target::Web(v)),
            Action::Like => match self.remember_song(&Target::Web(v)) {
                Ok(i) => self.like(i),
                Err(e) => self.notify(e.to_string()),
            },
            Action::Share => {
                self.context.copy_text(v.url());
                self.notify("Đã sao chép liên kết bài hát".into());
            }
            Action::Radio => {
                self.repeat = crate::Repeat::Off;
                self.download
                    .start_order(self.context.clone(), vec![v], Order::Station);
                self.pc.show_queue();
            }
            Action::Queue => {
                if !v.short_song() {
                    return self.notify("Hàng đợi chỉ nhận bài có thời lượng dưới 6 phút.".into());
                }
                if self.download.preview_pending() {
                    return self.notify("Chờ mở bài đang chọn rồi thêm vào hàng đợi.".into());
                }
                if self.current.is_none()
                    && let Some(track) = &self.preview
                    && track.video.is_some()
                {
                    if let Err(e) = self.download.enqueue(track, v) {
                        return self.notify(e);
                    }
                } else {
                    let i = match self.remember_song(&Target::Web(v)) {
                        Ok(i) => i,
                        Err(e) => return self.notify(e.to_string()),
                    };
                    if self.current == Some(i) || self.queue.contains(&i) {
                        return self.notify("Bài đã có trong hàng đợi".into());
                    }
                    if let Some(current) = self.current
                        && !self.queue.contains(&current)
                    {
                        self.queue.insert(0, current);
                    }
                    self.queue.push(i);
                }
                self.notify("Đã thêm vào hàng đợi".into());
            }
            Action::Download => {
                if let Some(job) = &self.pc.export {
                    if job.url == v.url() {
                        self.pc.export = None;
                        self.notify("Đã hủy tải".into());
                    } else {
                        self.notify(format!("Đang tải {}", job.title));
                    }
                    return;
                }
                if let Some(folder) = rfd::FileDialog::new()
                    .set_title("Chọn thư mục lưu nhạc")
                    .pick_folder()
                {
                    self.pc.export = Some(crate::online::Export::start(
                        self.context.clone(),
                        v,
                        folder,
                    ));
                    self.notify("Đang tải nhạc về máy…".into());
                }
            }
        }
    }
    pub(super) fn check_export(&mut self) {
        if let Some(result) = self.pc.export.as_ref().and_then(|job| job.poll()) {
            self.pc.export = None;
            match result {
                Err(e) => self.notify(e),
                Ok(path) => {
                    match self
                        .db
                        .import(std::slice::from_ref(&path))
                        .and_then(|_| self.db.songs())
                    {
                        Ok(songs) => {
                            self.songs = songs;
                            self.metadata.extend(&self.songs);
                            self.notify("Đã lưu nhạc và thêm vào thư viện".into());
                        }
                        Err(e) => {
                            self.error = format!(
                                "Đã lưu {} nhưng chưa thêm vào thư viện. {e}",
                                path.display()
                            )
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online::Preview;
    fn song(id: &str) -> Video {
        serde_json::from_value(serde_json::json!({"source":"YouTube","id":id,"title":"Một ngày","artist":"Chillies","duration":"3:10"})).unwrap()
    }
    #[test]
    fn six_buttons_are_separate_from_playback() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx, &crate::preferences::Preferences::default());
        let v = song("a");
        for (width, step) in [(510., 26.), (730., 29.), (1010., 33.)] {
            let mut clicked = None;
            let mut draw = |events| {
                let _ = ctx.run(
                    egui::RawInput {
                        events,
                        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1100., 160.))),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let r = Rect::from_min_size(pos2(20., 20.), vec2(width, 64.));
                            clicked = row(
                                ui,
                                r,
                                Row {
                                    index: 0,
                                    video: &v,
                                    selected: false,
                                    liked: false,
                                    downloading: false,
                                    cover: None,
                                },
                            );
                        });
                    },
                );
                clicked.take()
            };
            draw(vec![]);
            for (i, expected) in ACTIONS.iter().enumerate() {
                let pos = pos2(20. + width - 3. - (5.5 - i as f32) * step, 52.);
                let mut action = None;
                for pressed in [true, false] {
                    action = draw(vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            pressed,
                            button: egui::PointerButton::Primary,
                            modifiers: Default::default(),
                        },
                    ]);
                }
                assert_eq!(action, Some(*expected));
            }
        }
    }
    #[test]
    fn queued_tracks_keep_order_and_share_copies_only() {
        let ctx = egui::Context::default();
        let db = crate::Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
        let mut app = Meowsic::from_library(&ctx, db).unwrap();
        app.preview = Some(Preview::fixture(song("a")));
        for id in ["b", "c", "b"] {
            app.result_action(Action::Queue, song(id));
        }
        let mut long = song("long");
        long.duration = "6:00".into();
        app.result_action(Action::Queue, long);
        let (list, at) = app.download.queue(app.preview.as_ref()).unwrap();
        assert_eq!(at, 0);
        assert_eq!(
            list.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(),
            ["a", "b", "c"]
        );
        app.result_action(Action::Like, song("b"));
        assert!(app.songs[0].1);
        let output = ctx.run(Default::default(), |_| {
            app.result_action(Action::Share, song("b"))
        });
        assert!(
            output
                .platform_output
                .commands
                .iter()
                .any(|cmd| matches!(cmd,egui::OutputCommand::CopyText(s) if s==&song("b").url()))
        );
        assert!(!app.download.busy());
        assert_eq!(app.preview.unwrap().video.unwrap().id, "a");
    }
}
