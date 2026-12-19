use super::*;
use crate::preferences::{Preferences, RATES};
use std::{path::PathBuf, sync::mpsc};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

#[derive(Default)]
pub(super) struct State {
    pub wallpaper: Option<egui::TextureHandle>,
    path: Option<PathBuf>,
    picture: Option<mpsc::Receiver<Option<egui::ColorImage>>>,
    scan: Option<mpsc::Receiver<Vec<PathBuf>>>,
    filter: String,
    info: Option<&'static str>,
    qr: Option<egui::TextureHandle>,
    update: Option<mpsc::Receiver<Result<String, String>>>,
    update_text: String,
    checked: bool,
    pub obs: Option<crate::overlay::Obs>,
    pub island: crate::island::Island,
    pub preview: bool,
    reset_mood: bool,
}
fn fold(s: &str) -> String {
    s.to_lowercase()
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .map(|c| if c == 'đ' { 'd' } else { c })
        .collect()
}
fn row(ui: &mut Ui, label: &str, desc: &str, control: impl FnOnce(&mut Ui)) {
    let width = ui.available_width();
    let action = (width * 0.4).clamp(205., 340.);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(width - action - 10., 38.),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(width - action - 10.);
                ui.spacing_mut().item_spacing.y = 3.;
                ui.label(
                    egui::RichText::new(label)
                        .font(font(13.5, "medium"))
                        .color(fg(ui)),
                );
                if !desc.is_empty() {
                    ui.label(
                        egui::RichText::new(desc)
                            .font(font(11.5, "regular"))
                            .color(muted(ui)),
                    );
                }
            },
        );
        ui.allocate_ui_with_layout(
            vec2(action, 36.),
            egui::Layout::right_to_left(egui::Align::Center),
            control,
        );
    });
    ui.add_space(2.);
}
fn switch(ui: &mut Ui, value: &mut bool, label: &str) {
    let (r, res) = ui.allocate_exact_size(vec2(43., 24.), Sense::click());
    res.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *value, label));
    if res.clicked() {
        *value = !*value;
    }
    let t = ui.ctx().animate_bool(res.id, *value);
    ui.painter().rect_filled(
        r,
        12,
        if *value {
            accent(ui)
        } else {
            muted(ui).gamma_multiply(0.5)
        },
    );
    ui.painter()
        .circle_filled(pos2(r.left() + 12. + 19. * t, r.center().y), 9., C::WHITE);
    res.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label);
}
fn choose(ui: &mut Ui, key: &str, index: &mut usize, names: &[&str]) {
    egui::ComboBox::from_id_salt(key)
        .width(158.)
        .selected_text(names[*index])
        .show_ui(ui, |ui| {
            for (i, name) in names.iter().enumerate() {
                ui.selectable_value(index, i, *name);
            }
        });
}
fn scan_dirs(roots: Vec<PathBuf>, ctx: egui::Context) -> mpsc::Receiver<Vec<PathBuf>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut folders = roots;
        let mut files = vec![];
        let mut seen = std::collections::HashSet::new();
        while let Some(folder) = folders.pop() {
            if !seen.insert(folder.clone()) {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(folder) else {
                continue;
            };
            for entry in entries.flatten() {
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    folders.push(entry.path());
                } else if kind.is_file() && crate::supported(&entry.path()) {
                    files.push(entry.path());
                }
            }
        }
        files.sort();
        files.dedup();
        let _ = tx.send(files);
        ctx.request_repaint();
    });
    rx
}
fn check_version(url: String, ctx: egui::Context) -> mpsc::Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        use std::io::Read;
        let result = (|| -> Result<String, String> {
            let res = reqwest::blocking::Client::builder()
                .https_only(true)
                .timeout(Duration::from_secs(10))
                .build()
                .map_err(|_| "Không khởi tạo được HTTPS")?
                .get(url)
                .send()
                .and_then(|r| r.error_for_status())
                .map_err(|_| "Không tải được manifest HTTPS")?;
            let data: serde_json::Value =
                serde_json::from_reader(res.take(524288)).map_err(|_| "Manifest không hợp lệ")?;
            let version = data["version"]
                .as_str()
                .or_else(|| data["tag_name"].as_str())
                .or_else(|| data["latestVersion"].as_str())
                .ok_or("Thiếu phiên bản")?;
            Ok(format!(
                "Phiên bản trong manifest · {}",
                version.chars().take(32).collect::<String>()
            ))
        })();
        let _ = tx.send(result);
        ctx.request_repaint();
    });
    rx
}
impl Meowsic {
    pub(super) fn settings_update(&mut self, ctx: &egui::Context) {
        let state = &mut self.pc.settings;
        if self.prefs.wallpaper != state.path {
            state.path = self.prefs.wallpaper.clone();
            state.wallpaper = None;
            state.picture = None;
            if let Some(path) = state.path.clone() {
                let (tx, rx) = mpsc::channel();
                state.picture = Some(rx);
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    use std::io::Read;
                    let mut bytes = vec![];
                    let data = std::fs::File::open(path)
                        .ok()
                        .and_then(|f| f.take(12582913).read_to_end(&mut bytes).ok())
                        .and_then(|_| crate::artwork::decode(&bytes, 1920));
                    let _ = tx.send(data);
                    ctx.request_repaint();
                });
            }
        }
        if let Some(Ok(image)) = state.picture.as_ref().map(|rx| rx.try_recv()) {
            state.wallpaper =
                image.map(|img| ctx.load_texture("wallpaper", img, egui::TextureOptions::LINEAR));
            if state.wallpaper.is_none() {
                self.error = "Không đọc được ảnh nền. Chọn PNG, JPEG hoặc WebP dưới 12 MB.".into();
            }
            state.picture = None;
        }
        if !state.checked {
            state.checked = true;
            if self.prefs.check_updates && !self.prefs.manifest.is_empty() && !self.smoke {
                state.update = Some(check_version(self.prefs.manifest.clone(), ctx.clone()));
            }
        }
        if let Some(Ok(result)) = state.update.as_ref().map(|rx| rx.try_recv()) {
            state.update_text = result.unwrap_or_else(|e| e);
            state.update = None;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Questionmark)) && !ctx.wants_keyboard_input() {
            state.info = Some("Phím tắt");
        }
        if let Some(label) = state.info {
            let mut open = true;
            egui::Window::new(label).open(&mut open).default_width(430.).collapsible(false).show(ctx,|ui|{
                match label{
                    "Phím tắt"=>{for (key,action) in [("Space","Phát hoặc tạm dừng"),("F / Esc","Mở hoặc thoát Cinema"),("V / L","Video YouTube / lời trong Cinema"),("F11","Toàn màn hình Cinema"),("L / Q","Lời bài hát / hàng đợi"),("Ctrl + K","Tìm kiếm"),("Ctrl + ,","Cài đặt"),("Trái / Phải","Tua 5 giây"),("Shift + Trái / Phải","Chuyển bài"),("M / H","Tắt tiếng / yêu thích"),("Lên / Xuống","Âm lượng")]{ui.horizontal(|ui|{ui.add_sized([146.,22.],egui::Label::new(egui::RichText::new(key).strong()));ui.label(action);});}},
                    "Câu hỏi thường gặp"=>{for (q,a) in [("Làm sao mở Cinema?","Phát một bài, bấm ảnh bìa hoặc F. Với YouTube, nhấn V để chuyển sang video."),("Tại sao chưa thấy lời?","Đặt tệp .lrc cạnh bài hát hoặc chọn tìm lời trên LRCLIB khi có tên bài và nghệ sĩ."),("Nghe trực tuyến thế nào?","Bấm kết quả YouTube hoặc SoundCloud để phát. Một số bài chỉ cho nghe thử. Dán link TikTok để nghe âm thanh của video. Tìm bằng từ khóa TikTok sẽ gợi ý nhạc từ YouTube và SoundCloud."),("Dữ liệu lưu ở đâu?","Nhạc, hồ sơ và cài đặt được quản lý trên máy trong %LOCALAPPDATA%\\Meowsic-Rust.")]{ui.strong(q);ui.label(a);ui.add_space(7.);}},
                    "Giấy phép & Bản quyền"=>{ui.hyperlink_to("Rustamic 1.6.1 · AndrewNg (AndrewQng) · GPL-3.0-only","https://github.com/AndrewQng/DynamicRust");ui.label("Tích hợp vào Meowsic ngày 17/12/2026. Xem mã trong vendor/dynamic-rust.");ui.label("Meowsic dùng Rust, egui, wgpu, rodio, SQLite và Be Vietnam Pro (OFL). Các bộ lọc âm thanh kế thừa từ Meowsic PC dùng GPL-3.0-only. Bản quyền nhạc, ảnh và lời thuộc chủ sở hữu tương ứng.");ui.separator();egui::ScrollArea::vertical().max_height(260.).show(ui,|ui|{ui.label(include_str!("../../vendor/egui-wgpu/LICENSE-MIT"));ui.label(include_str!("../../assets/fonts/OFL.txt"));ui.label(include_str!("../../vendor/dynamic-rust/NOTICE"));ui.label(include_str!("../../vendor/dynamic-rust/LICENSE"));});},
                    _=>{let tex=state.qr.get_or_insert_with(||ctx.load_texture("QR gốc",crate::artwork::decode(include_bytes!("../../assets/ic_donate_qr.webp"),650).unwrap(),egui::TextureOptions::LINEAR));ui.vertical_centered(|ui|{ui.add(egui::Image::new(&*tex).max_size(vec2(360.,360.)));});}
                }
            });
            if !open {
                state.info = None;
            }
        }
        if let Some(Ok(files)) = state.scan.as_ref().map(|rx| rx.try_recv()) {
            state.scan = None;
            self.import(files);
        }
    }
    pub(super) fn settings_view(&mut self, ui: &mut Ui) {
        let state = &mut self.pc.settings;
        let w = ui.available_width();
        let (head, _) = ui.allocate_exact_size(vec2(w, 48.), Sense::hover());
        text(
            ui,
            rect(head, 0., 0., 151., 42.),
            "Cài đặt",
            26.,
            "extra",
            fg(ui),
        );
        if w > 660. {
            let status = if self.prefs.dynamic {
                "Đồng bộ màu bài hát"
            } else {
                "Màu nhấn cố định"
            };
            let chip = rect(head, 128., 8., 171., 26.);
            box_fill(ui, chip, 13, selection(ui), line(ui));
            ui.painter()
                .circle_filled(chip.left_center() + vec2(15., 0.), 5., accent(ui));
            text(
                ui,
                rect(chip, 28., 0., 141., 26.),
                status,
                12.,
                "medium",
                fg(ui),
            );
            if hit(ui, chip, "Bật/tắt đồng bộ màu")
                .on_hover_text("Bật/tắt đồng bộ màu")
                .clicked()
            {
                self.prefs.dynamic = !self.prefs.dynamic;
            }
        }
        let width = (w - 170.).min(298.);
        let search = rect(head, w - width, 1., width, 35.);
        box_fill(ui, search, 18, tile(ui), line(ui));
        let input = ui.put(
            search.shrink2(vec2(14., 8.)),
            egui::TextEdit::singleline(&mut state.filter)
                .frame(false)
                .hint_text("Tìm trong cài đặt…")
                .char_limit(90),
        );
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::K)) {
            input.request_focus();
        }
        let q = fold(state.filter.trim());

        let old_mode = self.mode;
        let mut mode = self.mode;
        let p = &mut self.prefs;
        let mut reset = false;
        let mut pick = false;
        let mut add_link = false;
        egui::ScrollArea::vertical()
            .id_salt(("pc-settings", &q))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 9.);
                let mut group = "Tài khoản";
                let mut title = "";
                macro_rules! item {
                    ($name:expr,$desc:expr,$control:expr) => {{
                        if q.is_empty()
                            || fold(&format!("{} {} {}", group, $name, $desc)).contains(&q)
                        {
                            if title != group {
                                if !title.is_empty() {
                                    ui.add_space(6.);
                                    ui.separator();
                                    ui.add_space(7.);
                                }
                                ui.label(
                                    egui::RichText::new(group)
                                        .font(font(16.5, "bold"))
                                        .color(fg(ui)),
                                );
                                ui.add_space(5.);
                                title = group;
                            }

                            ui.push_id(($name, ui.next_auto_id()), |ui| {
                                row(ui, $name, $desc, $control)
                            });
                        }
                    }};
                }
                macro_rules! toggle {
                    ($name:expr,$desc:expr,$value:expr) => {
                        item!($name, $desc, |ui| switch(ui, &mut $value, $name))
                    };
                }

                item!(
                    "Chỉnh sửa hồ sơ",
                    "Tên hiển thị trên máy. Chưa kết nối tài khoản đám mây.",
                    |ui| {
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut p.name)
                                .desired_width(157.)
                                .char_limit(36),
                        );
                        if field.lost_focus() && p.name.trim().is_empty() {
                            p.name = "Khách".into();
                        }
                    }
                );
                group = "Giao diện & Màu bài hát";
                item!(
                    "Phong cách giao diện",
                    if mode == Mode::Glass && !self.backdrop.active {
                        "Liquid Glass · Nền dự phòng"
                    } else {
                        "Dùng chung bố cục và thanh phát bên dưới."
                    },
                    |ui| {
                        for m in Mode::ALL.into_iter().rev() {
                            let (r, res) = ui.allocate_exact_size(
                                vec2(if m == Mode::Glass { 95. } else { 48. }, 30.),
                                Sense::click(),
                            );
                            box_fill(
                                ui,
                                r,
                                14,
                                if m == mode { selection(ui) } else { tile(ui) },
                                if m == mode { accent(ui) } else { line(ui) },
                            );
                            center(
                                ui,
                                r,
                                m.label(),
                                11.5,
                                "bold",
                                if m == mode { accent(ui) } else { fg(ui) },
                            );
                            if res
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                mode = m;
                            }
                        }
                    }
                );
                item!(
                    "Mẫu giao diện nhanh",
                    "Điều chỉnh khoảng cách, ảnh bìa và hiệu ứng.",
                    |ui| {
                        ui.menu_button("Chọn mẫu", |ui| {
                            for (i, name) in
                                ["Cân bằng", "Tập trung", "Kính mềm"].iter().enumerate()
                            {
                                if ui.button(*name).clicked() {
                                    p.density = [1, 0, 2][i];
                                    p.shape = [0, 2, 1][i];
                                    p.backdrop = i == 2;
                                    p.reduce = i == 1;
                                    p.saver = i == 1;
                                    mode = [Mode::Dark, Mode::Light, Mode::Glass][i];
                                    ui.close();
                                }
                            }
                        });
                    }
                );
                toggle!(
                    "Đồng bộ màu nhấn theo bài hát đang phát",
                    "Lấy màu từ ảnh bìa cho nút, thanh tua và lời bài hát.",
                    p.dynamic
                );
                item!(
                    "Màu nhấn cố định",
                    "Chọn một màu để tắt đồng bộ tự động.",
                    |ui| {
                        if ui.color_edit_button_srgb(&mut p.color).changed() {
                            p.dynamic = false;
                        }
                        for rgb in [
                            [255, 65, 94],
                            [255, 145, 65],
                            [53, 196, 126],
                            [46, 176, 244],
                            [163, 117, 252],
                        ] {
                            let (r, res) = ui.allocate_exact_size(vec2(23., 25.), Sense::click());
                            ui.painter().circle_filled(
                                r.center(),
                                9.,
                                C::from_rgb(rgb[0], rgb[1], rgb[2]),
                            );
                            if res.hovered() || (!p.dynamic && p.color == rgb) {
                                ui.painter().circle_stroke(
                                    r.center(),
                                    11.,
                                    Stroke::new(1_f32, fg(ui)),
                                );
                            }
                            if res
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                p.dynamic = false;
                                p.color = rgb;
                            }
                        }
                    }
                );
                item!("Phông chữ ứng dụng", "", |ui| choose(
                    ui,
                    "font",
                    &mut p.font,
                    &["Be Vietnam Pro", "Segoe UI", "Tahoma"]
                ));
                group = "Tâm trạng & Gợi ý";
                toggle!("Gợi ý theo nhạc đang nghe","Học từ lượt nghe, bỏ qua, bài thích và playlist trên máy. Tắt để xóa dữ liệu đã học.",p.learn_mood);
                item!("Đặt lại tâm trạng","Xóa dữ liệu đã học và tâm trạng đã chọn. Giữ lịch sử, bài thích và playlist.",|ui|{
                    if ui.button("Đặt lại gợi ý").clicked(){self.listener=Default::default();state.reset_mood=true;}
                });
                group = "Tự động phát & Chất lượng âm thanh";
                toggle!(
                    "Tự động phát",
                    "Radio YouTube và SoundCloud tự thêm bài. Chế độ tiết kiệm dữ liệu chỉ phát danh sách sẵn có.",
                    p.autoplay
                );
                item!("Mức khám phá","Từ 60% có thể tra tên nghệ sĩ qua MusicBrainz và ListenBrainz để tìm gương mặt mới.",|ui|{
                    ui.add(egui::Slider::new(&mut p.discovery,0..=100).suffix("%"));
                });
                item!(
                    "Chất lượng stream",
                    "AAC tương thích. Video tối đa 720p, chế độ tự động dùng 360p ở cửa sổ nhỏ.",
                    |ui| choose(
                        ui,
                        "quality",
                        &mut p.quality,
                        &["Cao", "Tự động", "Tiết kiệm dữ liệu"]
                    )
                );
                toggle!(
                    "Tiết kiệm dữ liệu",
                    "Tắt đệm trước bài kế, chọn AAC nhẹ hơn nếu có và giới hạn video ở 360p.",
                    p.data_saver
                );
                item!(
                    "Tốc độ phát mặc định",
                    "Đồng bộ với thanh phát nhạc.",
                    |ui| {
                        let old = p.speed;
                        choose(
                            ui,
                            "rate",
                            &mut p.speed,
                            &[
                                "0.5×", "0.75×", "1×", "1.15×", "1.25×", "1.5×", "1.75×", "2×",
                            ],
                        );
                        if p.speed != old {
                            if let Err(e) = self.audio.change_speed(RATES[p.speed]) {
                                self.error = e.to_string();
                                p.speed = old;
                            } else {
                                self.speed = RATES[p.speed];
                            }
                        }
                    }
                );
                group = "Âm thanh";
                let current=if self.audio.active.is_empty(){"Chọn loa hoặc tai nghe".to_owned()}else{format!("Đầu ra hiện tại · {}",self.audio.active)};
                item!("Thiết bị phát",&current,|ui|{
                    if ui.button("Nối lại").clicked(){self.audio.reconnect=true;}
                    let name=if p.output.is_empty(){"Mặc định Windows"}else{self.audio.devices.iter().find(|(id,_)|id==&p.output).map(|(_,s)|s.as_str()).unwrap_or("Đang dùng mặc định")};
                    egui::ComboBox::from_id_salt("audio-out").width((ui.available_width()-4.).max(90.)).truncate().selected_text(name).show_ui(ui,|ui|{
                        ui.selectable_value(&mut p.output,String::new(),"Mặc định Windows");
                        for (id,name) in &self.audio.devices {ui.selectable_value(&mut p.output,id.clone(),name);}
                    });
                });
                item!(
                    "Bộ giải mã Rust",
                    "Phát trực tiếp trong ứng dụng.",
                    |ui| {
                        ui.weak("rodio · Luôn bật");
                    }
                );
                item!(
                    "Equalizer 10 dải",
                    "Điều chỉnh từng dải từ −12 đến +12 dB.",
                    |ui| {
                        switch(ui, &mut self.effects.enabled, "Bật Equalizer");
                        if ui.button("Chỉnh EQ").clicked() {
                            self.effects_open = true;
                        }
                    }
                );
                toggle!(
                    "Chuẩn hóa âm lượng",
                    "Tự động cân bằng âm lượng giữa các bài.",
                    self.effects.normalize
                );
                group = "Dynamic Island · Rustamic";
                toggle!("Bật Rustamic cùng Meowsic","Hiển thị trên desktop. Tự đóng cùng Meowsic.",p.island);
                item!("Rustamic Studio","Tùy chỉnh Liquid Glass, vị trí, lời bài hát và điều khiển media Windows.",|ui|{
                    if ui.button("Mở Studio").clicked(){
                        match state.island.studio(self.smoke){
                            Ok(())=>p.island=true,
                            Err(e)=>self.error=format!("Không mở được Studio. {e}"),
                        }
                    }
                });
                item!("Chạy độc lập","Giữ Island trên desktop cả khi đóng Meowsic. Thoát từ khay hệ thống.",|ui|{
                    if ui.button("Chạy độc lập").clicked(){
                        match state.island.standalone(){
                            Ok(())=>p.island=false,
                            Err(e)=>self.error=format!("Không mở được Rustamic. {e}"),
                        }
                    }
                });
                item!("Rustamic 1.6.1 · AndrewNg","DynamicRust · GPL-3.0-only",|ui|{
                    ui.hyperlink_to("Mã nguồn","https://github.com/AndrewQng/DynamicRust");
                });
                group = "Thư viện";
                item!(
                    "Thêm nhạc từ thư mục trên máy tính",
                    if state.scan.is_some() {
                        "Đang quét thư mục…"
                    } else {
                        "Quét cả thư mục con, giữ nguyên tệp nhạc gốc."
                    },
                    |ui| {
                        if ui
                            .add_enabled(state.scan.is_none(), egui::Button::new("Thêm thư viện"))
                            .clicked()
                            && let Some(path) = rfd::FileDialog::new().pick_folder()
                        {
                            if !p.folders.contains(&path) {
                                p.folders.push(path.clone());
                            }
                            state.scan = Some(scan_dirs(vec![path], ui.ctx().clone()));
                        }
                    }
                );
                if !p.folders.is_empty() {
                    let mut remove = None;
                    for (i, folder) in p.folders.iter().enumerate() {
                        item!(
                            "Thư mục đã chọn",
                            &folder.display().to_string(),
                            |ui| {
                                if ui.button("Bỏ liên kết").clicked() {
                                    remove = Some(i);
                                }
                                if ui.button("Quét lại").clicked() {
                                    state.scan =
                                        Some(scan_dirs(vec![folder.clone()], ui.ctx().clone()));
                                }
                            }
                        );
                    }
                    if let Some(i) = remove {
                        p.folders.remove(i);
                    }
                }
                item!(
                    "Nhập bài hát",
                    "Thêm tệp hoặc đường dẫn âm thanh trực tiếp.",
                    |ui| {
                        pick = ui.button("Chọn tệp").clicked();
                        add_link = ui.button("Link HTTPS").clicked();
                    }
                );
                item!(
                    "Bộ nhớ đệm bài hát",
                    &format!(
                        "{:.1} MB · Tối đa 256 MB trong phiên, giữ bài đang phát.",
                        self.download.bytes() as f64 / 1048576.
                    ),
                    |ui| {
                        if ui.button("Dọn bộ nhớ").clicked() {
                            self.download.clear_cache();
                        }
                    }
                );
                group = "Hiển thị & Lời bài hát";
                toggle!(
                    "Hiển thị ảnh nền động toàn ứng dụng",
                    "Dùng ảnh bìa làm nền mờ khi phát.",
                    p.backdrop
                );
                item!(
                    "Ảnh nền tùy chỉnh từ máy tính",
                    "PNG, JPEG hoặc WebP · tối đa 12 MB.",
                    |ui| {
                        if ui.button("Chọn ảnh").clicked()
                            && let Some(path) = rfd::FileDialog::new()
                                .add_filter("Ảnh", &["jpg", "jpeg", "png", "webp"])
                                .pick_file()
                        {
                            p.wallpaper = Some(path);
                            p.backdrop = true;
                        }
                        if p.wallpaper.is_some() && ui.button("Dùng ảnh bài hát").clicked() {
                            p.wallpaper = None;
                        }
                    }
                );
                toggle!("Phát sáng câu lời đang hát", "", p.glow);
                toggle!(
                    "Hiện thanh căn chỉnh độ trễ lời",
                    "Sớm hoặc muộn 100 ms mỗi lần.",
                    p.offset
                );
                item!("Căn lề lời bài hát", "", |ui| choose(
                    ui,
                    "align",
                    &mut p.align,
                    &["Căn trái", "Căn giữa", "Căn phải"]
                ));
                item!(
                    "Kích thước khung video Cinematic Mode",
                    "Áp dụng cho cả ảnh bìa và video.",
                    |ui| {
                        if ui.button("100%").clicked() {
                            p.scale = 100;
                        }
                        ui.spacing_mut().slider_width = 92.;
                        ui.add(
                            egui::Slider::new(&mut p.scale, 70..=140)
                                .step_by(5.)
                                .suffix("%"),
                        );
                    }
                );
                toggle!("Giảm chuyển động", "Chuyển màu ngay khi đổi bài.", p.reduce);
                toggle!(
                    "Chế độ tiết kiệm CPU",
                    "Giảm nhịp cập nhật, tắt hiệu ứng kính desktop và ảnh nền.",
                    p.saver
                );
                item!("Mật độ danh sách bài hát", "", |ui| choose(
                    ui,
                    "density",
                    &mut p.density,
                    &["Gọn", "Cân bằng", "Thoáng"]
                ));
                item!("Kiểu dáng ảnh bìa", "", |ui| choose(
                    ui,
                    "shape",
                    &mut p.shape,
                    &["Bo góc", "Bo tròn mềm", "Vuông sắc nét", "Đĩa tròn"]
                ));
                item!("Độ đậm chữ tiêu đề", "", |ui| choose(
                    ui,
                    "weight",
                    &mut p.weight,
                    &["Vừa", "Đậm", "Rất đậm"]
                ));
                item!(
                    "Khôi phục giao diện gốc",
                    "Giữ nguyên thư viện và thiết lập âm thanh.",
                    |ui| {
                        reset = ui.button("Đặt về mặc định").clicked();
                    }
                );
                group = "OBS & Streamer Overlay";
                toggle!(
                    "Bật OBS Mode",
                    "Browser Source 620 × 160, chỉ trên máy này.",
                    p.obs
                );
                item!(
                    "Đường dẫn Browser Source cho OBS",
                    crate::overlay::URL,
                    |ui| {
                        if ui.button("Sao chép link").clicked() {
                            ui.ctx().copy_text(crate::overlay::URL.into());
                        }
                        if ui
                            .add_enabled(p.obs, egui::Button::new("Xem trước"))
                            .clicked()
                        {
                            state.preview = true;
                        }
                    }
                );
                item!("Kiểu hiển thị trên OBS", "", |ui| choose(
                    ui,
                    "obs",
                    &mut p.obs_style,
                    &[
                        "Đồng bộ",
                        "Liquid Glass",
                        "Kính mờ",
                        "Tối sắc nét",
                        "Gọn nhẹ"
                    ]
                ));
                toggle!("Tự ẩn khi tạm dừng nhạc", "Áp dụng cho OBS.", p.obs_hide);
                toggle!(
                    "Hiện thời gian còn lại",
                    "Áp dụng cho OBS.",
                    p.obs_remaining
                );
                group = "Hệ thống & Cập nhật";
                toggle!(
                    "Kiểm tra khi mở ứng dụng",
                    "Đọc phiên bản từ manifest HTTPS. Bản Rust chưa có bộ cài tự động.",
                    p.check_updates
                );
                item!(
                    "URL Manifest cập nhật",
                    "Chỉ dùng manifest dành cho Meowsic Rust.",
                    |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut p.manifest)
                                .desired_width(200.)
                                .hint_text("https://…")
                                .char_limit(512),
                        );
                    }
                );
                item!(
                    concat!("Meowsic Rust v", env!("CARGO_PKG_VERSION")),
                    if state.update.is_some() {
                        "Đang kiểm tra…"
                    } else {
                        &state.update_text
                    },
                    |ui| {
                        if ui
                            .add_enabled(
                                state.update.is_none() && !p.manifest.trim().is_empty(),
                                egui::Button::new("Kiểm tra cập nhật"),
                            )
                            .clicked()
                        {
                            state.update = Some(check_version(
                                p.manifest.trim().to_owned(),
                                ui.ctx().clone(),
                            ));
                        }
                    }
                );
                item!(
                    "Phím tắt bàn phím PC",
                    "F mở Cinema, L bật lời, V bật video, Esc để thoát.",
                    |ui| {
                        if ui.button("Xem phím tắt").clicked() {
                            state.info = Some("Phím tắt");
                        }
                    }
                );
                group = "Thông tin ứng dụng";
                item!(
                    "Câu hỏi thường gặp",
                    "Nguồn nhạc, lời bài hát và dữ liệu trên máy.",
                    |ui| {
                        if ui.button("Xem FAQ").clicked() {
                            state.info = Some("Câu hỏi thường gặp");
                        }
                    }
                );
                item!(
                    "Giấy phép & Bản quyền",
                    "Các thành phần mã nguồn mở.",
                    |ui| {
                        if ui.button("Xem giấy phép").clicked() {
                            state.info = Some("Giấy phép & Bản quyền");
                        }
                    }
                );
                item!(
                    "Tác giả & Ủng hộ",
                    "Meowsic PC · Dương Minh Quang",
                    |ui| {
                        if ui.button("Mã QR ủng hộ").clicked() {
                            state.info = Some("Ủng hộ tác giả");
                        }
                    }
                );
                if title.is_empty() {
                    ui.weak("Không tìm thấy mục cài đặt phù hợp.");
                }
                ui.add_space(18.);
                ui.weak(&self.gpu);
            });
        if reset {
            let original = std::mem::take(p);
            *p = Preferences {
                name: original.name,
                folders: original.folders,
                autoplay: original.autoplay,
                discovery: original.discovery,
                learn_mood: original.learn_mood,
                quality: original.quality,
                data_saver: original.data_saver,
                speed: original.speed,
                obs: original.obs,
                obs_style: original.obs_style,
                obs_hide: original.obs_hide,
                obs_remaining: original.obs_remaining,
                island: original.island,
                manifest: original.manifest,
                check_updates: original.check_updates,
                ..Default::default()
            };
            mode = Mode::Dark;
        }
        if std::mem::take(&mut state.reset_mood) {
            self.download.radio.reset(&self.db);
            self.reco.reset(&self.db);
            self.home.invalidate();
            self.refresh_picks();
        }
        if old_mode != mode {
            self.appearance(mode);
        }
        if pick {
            self.choose_files();
        }
        if add_link {
            self.pc.link = true;
        }
    }
}
#[test]
fn settings_vietnamese_search() {
    assert_eq!(fold("Đồng bộ màu bài hát"), "dong bo mau bai hat");
    assert!(
        crate::artwork::decode(include_bytes!("../../assets/ic_donate_qr.webp"), 128).is_some()
    );
}
