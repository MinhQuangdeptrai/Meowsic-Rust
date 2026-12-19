//! Single native music workspace with a full-width now-playing view.
use super::{Meowsic, View, icons, theme, title, youtube::Source};
use eframe::egui::{
    self, Align2, Color32 as C, FontFamily, FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    Vec2, pos2, vec2,
};
use std::time::{Duration, Instant};

mod cinema;
mod feed;
mod navigation;
mod overlays;
mod pages;
mod player;
mod saved;
pub(crate) mod search;
use saved::{Editor, Target};
mod settings;

use theme::Mode;
fn fg(ui: &Ui) -> C {
    ui.visuals().text_color()
}
fn muted(ui: &Ui) -> C {
    ui.visuals().weak_text_color()
}
fn line(ui: &Ui) -> C {
    if ui.visuals().dark_mode {
        C::from_white_alpha(22)
    } else {
        C::from_black_alpha(20)
    }
}
fn tile(ui: &Ui) -> C {
    if ui.visuals().dark_mode {
        C::from_white_alpha(17)
    } else {
        C::from_black_alpha(11)
    }
}
#[derive(Default, Copy, Clone, PartialEq)]
enum Filter {
    #[default]
    All,
    Youtube,
    SoundCloud,
    Tiktok,
    Local,
}

#[derive(Default)]
pub struct Desktop {
    pub(super) cinema: bool,
    video: Option<crate::video::Video>,
    video_on: bool,
    settings: settings::State,
    previous_color: Option<C>,
    collapsed: bool,
    playlist_counts: std::collections::HashMap<i64, usize>,
    genre: usize,
    filter: Filter,
    panel: Option<bool>,
    queue_tab: bool,
    editor: Option<Editor>,
    export: Option<crate::online::Export>,
    saved_error: String,
    notice: Option<(Instant, String)>,
    playlist_first: std::collections::HashMap<i64, Option<usize>>,
    link: bool,
    pub(super) sleep: Option<Instant>,
    unmute: f32,
    avatar: Option<egui::TextureHandle>,
    thumbs: Option<crate::artwork::Thumbnails>,
}

fn accent(ui: &Ui) -> C {
    ui.visuals().hyperlink_color
}
fn selection(ui: &Ui) -> C {
    ui.visuals().selection.bg_fill
}
impl Desktop {
    pub(super) fn smoke_video_ready(&self) -> bool {
        if let Some(v) = &self.video {
            assert!(v.error.is_none(), "{:?}", v.error);
            return v.timestamp.is_some_and(|t| t >= 650);
        }
        false
    }
    pub(super) fn show_queue(&mut self) {
        self.panel = Some(true);
        self.queue_tab = true;
    }
    pub(super) fn showing_queue(&self) -> bool {
        self.panel == Some(true) && self.queue_tab
    }
    pub(super) fn youtube_filter(&mut self) {
        self.filter = Filter::Youtube;
    }
    pub(super) fn reset_filter(&mut self) {
        self.filter = Filter::Local;
    }
}
fn rect(parent: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(parent.min + vec2(x, y), vec2(w.max(0.), h.max(0.)))
}
fn child(ui: &mut Ui, area: Rect, name: &str) -> Ui {
    let mut region = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(area)
            .id_salt(name)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    region.set_clip_rect(area.intersect(ui.clip_rect()));
    region
}
fn font(size: f32, weight: &'static str) -> FontId {
    FontId::new(size, FontFamily::Name(weight.into()))
}
// Omit unsupported decorative symbols in labels without changing the stored title.
pub(crate) fn label_text(ui: &Ui, caption: &str, font: &FontId) -> String {
    ui.fonts(|fonts| {
        caption
            .chars()
            .filter(|&c| c.is_alphanumeric() || c.is_ascii() || fonts.has_glyph(font, c))
            .collect::<String>()
            .trim()
            .to_owned()
    })
}
fn text(ui: &Ui, r: Rect, caption: &str, size: f32, weight: &'static str, color: C) {
    if r.width() <= 1. || !ui.is_rect_visible(r) {
        return;
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        label_text(ui, caption, &font(size, weight)).replace(['\n', '\r'], " "),
        font(size, weight),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width());
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        pos2(r.left(), r.center().y - galley.size().y / 2.),
        galley,
        color,
    );
}
fn center(ui: &Ui, r: Rect, caption: &str, size: f32, weight: &'static str, color: C) {
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        caption,
        font(size, weight),
        color,
    );
}
fn box_fill(ui: &Ui, r: Rect, round: u8, color: C, border: C) {
    ui.painter().rect(
        r,
        round,
        color,
        Stroke::new(1_f32, border),
        StrokeKind::Inside,
    );
}
fn divider(ui: &Ui, r: Rect, y: f32) {
    ui.painter()
        .hline(r.x_range(), r.top() + y, Stroke::new(1_f32, line(ui)));
}
fn hit(ui: &Ui, r: Rect, name: &str) -> Response {
    let res = ui
        .interact(r, ui.id().with(name), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    res.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    res
}
fn image(ui: &Ui, r: Rect, icon: &icons::Icon, size: f32, color: C) {
    let img = icon.image(ui, size).tint(color);
    let dims = img.size().unwrap_or(Vec2::splat(size));
    let scale = (size / dims.y).min(1.);
    img.paint_at(ui, Rect::from_center_size(r.center(), dims * scale));
}
fn tool(
    ui: &Ui,
    r: Rect,
    icon: Option<&icons::Icon>,
    glyph: &str,
    tip: &str,
    active: bool,
) -> Response {
    let res = hit(ui, r, tip);
    if res.hovered() || active {
        ui.painter()
            .rect_filled(r, 9, if active { selection(ui) } else { line(ui) });
    }
    let color = if active {
        accent(ui)
    } else if res.hovered() {
        fg(ui)
    } else {
        muted(ui)
    };
    if let Some(ic) = icon {
        image(ui, r, ic, 17., color)
    } else if matches!(glyph, "→" | "←") {
        let d = if glyph == "→" { 1. } else { -1. };
        let c = r.center();
        let pen = Stroke::new(1.7_f32, color);
        ui.painter()
            .line_segment([c - vec2(7., 0.), c + vec2(7., 0.)], pen);
        for dy in [-5., 5.] {
            ui.painter()
                .line_segment([c + vec2(d, dy), c + vec2(d * 7., 0.)], pen);
        }
    } else {
        center(ui, r, glyph, 17., "medium", color);
    }
    res.on_hover_text(tip)
}
fn pill(ui: &Ui, r: Rect, label: &str, active: bool) -> bool {
    let res = hit(ui, r, label);
    box_fill(
        ui,
        r,
        20,
        if active {
            selection(ui)
        } else if res.hovered() {
            line(ui)
        } else {
            C::from_white_alpha(12)
        },
        if active { accent(ui) } else { line(ui) },
    );
    center(
        ui,
        r,
        label,
        12.,
        "bold",
        if active { accent(ui) } else { fg(ui) },
    );
    res.clicked()
}
fn button(ui: &Ui, r: Rect, label: &str) -> bool {
    let res = hit(ui, r, label);
    box_fill(
        ui,
        r,
        18,
        if res.hovered() {
            accent(ui).gamma_multiply(1.1)
        } else {
            accent(ui)
        },
        C::TRANSPARENT,
    );
    center(ui, r, label, 12.5, "bold", C::WHITE);
    res.clicked()
}
fn avatar(ui: &Ui, tex: &egui::TextureHandle, r: Rect, round: u8) {
    egui::Image::new(tex)
        .uv(crate::artwork::fill_uv(tex.size_vec2(), r.size()))
        .corner_radius(round)
        .paint_at(ui, r);
}
fn shell(ui: &mut Ui, r: Rect, id: &str) -> Ui {
    let glass = ui.visuals().panel_fill.a() < 255;
    box_fill(
        ui,
        r,
        20,
        ui.visuals().panel_fill,
        if glass {
            C::from_white_alpha(55)
        } else {
            line(ui)
        },
    );
    // The rounded stroke belongs to the same path as the glass. Separate
    // horizontal lines or a trapezoid create seams at the corner tangents.
    child(ui, r.shrink(1.), id)
}

impl Meowsic {
    fn prepare_lyrics(&mut self, ctx: &egui::Context, path: &str) {
        self.lyrics.duration = self.audio.duration;
        // Use the same unmodified metadata published to Windows media controls.
        // The display title for a saved track may already have been shortened.
        let video = self
            .preview
            .as_ref()
            .and_then(|p| p.video.as_ref())
            .or_else(|| self.current.and_then(|i| self.saved.get(&i)));
        let local_title;
        let name = if !self.art.title.is_empty() {
            self.art.title.as_str()
        } else if let Some(v) = video {
            v.title.as_str()
        } else if let Some(i) = self.current {
            local_title = title(&self.songs[i].0);
            &local_title
        } else {
            return;
        };
        self.lyrics.follow(
            ctx,
            crate::lyrics::Track {
                title: name,
                artist: &self.art.artist,
                path,
                online: video.is_some(),
                video_id: video
                    .filter(|v| v.source == Source::YouTube)
                    .map(|v| v.id.as_str()),
            },
            &self.pc.settings.island,
            &self.db,
        );
    }
    pub(super) fn refresh_picks(&mut self) {
        self.sync_profile();
        self.picks =
            self.reco
                .profile
                .local(&self.songs, &self.metadata.rows, self.listener.choice);
    }
    fn navigate(&mut self, view: View) {
        self.error.clear();
        self.query.clear();
        if self.context.screen_rect().width() <= 1020. {
            self.pc.panel = None;
        }
        self.pc.filter = if view == View::Library {
            Filter::Local
        } else {
            Filter::All
        };
        if view == View::Picks {
            self.refresh_picks();
            if self.view != View::Picks && self.home.profile_changed(&self.reco.profile) {
                self.home.invalidate();
            }
        }
        if let View::Playlist(id) = view {
            match self.db.members(id) {
                Ok(ids) => self.members = ids,
                Err(e) => {
                    self.error = e.to_string();
                    return;
                }
            }
        }
        self.view = view;
        self.context.request_repaint();
    }
    fn choose_files(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter("Nhạc", super::FORMATS)
            .pick_files()
        {
            self.import(files);
        }
    }
    fn local_rows(&self) -> Vec<usize> {
        let mut ids = match self.view {
            View::Picks => self.picks.clone(),
            View::History => self.history.clone(),
            View::Playlist(_) => self.members.clone(),
            View::Queue => self.queue.clone(),
            View::Favourites => (0..self.songs.len()).filter(|&i| self.songs[i].1).collect(),
            View::Library => (0..self.songs.len())
                .filter(|i| !self.saved.contains_key(i))
                .collect(),
            _ => vec![],
        };
        if self.view != View::Picks && !self.query.is_empty() {
            let q = self.query.to_lowercase();
            ids.retain(|&i| {
                if let Some(v) = self.saved.get(&i) {
                    v.title.to_lowercase().contains(&q) || v.artist.to_lowercase().contains(&q)
                } else {
                    self.metadata.rows[i].matches(&self.songs[i].0, &q)
                }
            });
        }
        ids
    }
    fn appearance(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        if let Err(e) = self.db.set_appearance(mode) {
            self.error = e.to_string();
            return;
        }
        self.mode = mode;
        self.backdrop
            .set(if self.prefs.saver { Mode::Dark } else { mode });
        theme::apply(&self.context, mode);
        self.context.request_repaint();
    }
    fn show_panel(&self) -> bool {
        self.pc.panel.unwrap_or(false)
    }
    fn toggle_panel(&mut self, queue: bool) {
        self.pc.panel = Some(!self.show_panel() || self.pc.queue_tab != queue);
        self.pc.queue_tab = queue;
    }
    fn playlist_dialog(&mut self, ctx: &egui::Context) {
        self.saved_dialog(ctx);
        if self.pc.link {
            let mut open = true;
            egui::Window::new("Thêm từ link")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    if let Err(e) = self.download.ui(ui) {
                        self.error = e;
                    }
                    if !self.error.is_empty() {
                        ui.colored_label(C::LIGHT_RED, &self.error);
                    }
                });
            self.pc.link = open && !self.download.busy();
        }
    }
    pub(super) fn music_ui(&mut self, ctx: &egui::Context) {
        if self.pc.avatar.is_none() {
            let img = image::load_from_memory(include_bytes!("../../assets/launcher.png"))
                .unwrap()
                .thumbnail(144, 144)
                .into_rgba8();
            self.pc.avatar = Some(ctx.load_texture(
                "Meowsic PC",
                egui::ColorImage::from_rgba_unmultiplied(
                    [img.width() as usize, img.height() as usize],
                    &img,
                ),
                egui::TextureOptions::LINEAR,
            ));
        }
        self.pc
            .thumbs
            .get_or_insert_with(|| crate::artwork::Thumbnails::new(ctx.clone()))
            .poll(ctx);
        self.settings_update(ctx);
        self.check_export();
        let visible = self.local_rows();
        self.update_media(&visible);
        let was_cinema = self.pc.cinema;
        self.shortcuts(ctx, &visible);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let all = ui.max_rect();
                let glass = self.mode == Mode::Glass;
                let art = self.art.palette.as_ref().map(|p| p.0);
                let target = self
                    .prefs
                    .accent(art, self.mode == Mode::Light && !self.pc.cinema);
                let mut color = target;
                if !self.prefs.saver
                    && !self.prefs.reduce
                    && let Some(old) = self.pc.previous_color
                    && old != target
                {
                    let channel = |a: u8, b: u8| {
                        let diff = b as i16 - a as i16;
                        (a as i16 + diff.signum() * ((diff.abs() + 4) / 5)) as u8
                    };
                    color = C::from_rgb(
                        channel(old.r(), target.r()),
                        channel(old.g(), target.g()),
                        channel(old.b(), target.b()),
                    );
                    ctx.request_repaint_after(Duration::from_millis(16));
                }
                self.pc.previous_color = Some(color);
                self.prefs.paint(ui, color);
                if self.pc.cinema {
                    self.cinema_ui(ui, &visible);
                    return;
                }
                self.pc.video = None;
                self.pc.video_on = false;
                if !self.backdrop.active {
                    ui.painter().rect_filled(all, 0, self.mode.base());
                    if glass {
                        if let Some((_, tex)) = &self.art.palette {
                            egui::Image::new(tex).paint_at(ui, all);
                        } else {
                            let mut mesh = egui::Mesh::default();
                            for (pos, c) in [
                                (all.left_top(), C::from_rgb(91, 68, 119)),
                                (all.right_top(), C::from_rgb(28, 60, 86)),
                                (all.right_bottom(), C::from_rgb(52, 41, 75)),
                                (all.left_bottom(), C::from_rgb(28, 46, 72)),
                            ] {
                                mesh.colored_vertex(pos, c);
                            }
                            mesh.add_triangle(0, 1, 2);
                            mesh.add_triangle(0, 2, 3);
                            ui.painter().add(mesh);
                        }
                    }
                } else {
                    ui.painter()
                        .rect_filled(all, 0, C::from_rgba_unmultiplied(20, 23, 36, 72));
                }
                if self.prefs.backdrop && !self.prefs.saver {
                    if let Some(tex) = self
                        .pc
                        .settings
                        .wallpaper
                        .as_ref()
                        .or_else(|| self.art.palette.as_ref().map(|p| &p.1))
                    {
                        egui::Image::new(tex)
                            .tint(C::from_white_alpha(if self.backdrop.active {
                                75
                            } else {
                                225
                            }))
                            .paint_at(ui, all);
                        let bg = ui.visuals().panel_fill;
                        ui.visuals_mut().panel_fill = C::from_rgba_unmultiplied(
                            bg.r(),
                            bg.g(),
                            bg.b(),
                            if glass {
                                140
                            } else if self.mode == Mode::Light {
                                222
                            } else {
                                158
                            },
                        );
                    }
                }
                let pad = if all.width() < 950. { 7. } else { 10. };
                let inner = all.shrink(pad);
                let h = inner.height() - 86.;
                let left = if self.pc.collapsed {
                    64.
                } else if all.width() < 950. {
                    186.
                } else {
                    232.
                };
                let main = rect(inner, left + 10., 0., inner.width() - left - 10., h);
                if self.show_panel() {
                    let mut now = shell(ui, rect(inner, 0., 0., inner.width(), h), "now");
                    self.now_playing(&mut now);
                } else {
                    self.sidebar(&mut shell(ui, rect(inner, 0., 0., left, h), "side"));
                    self.stage(&mut shell(ui, main, "main"));
                }
                let bar = rect(inner, 0., h + 8., inner.width(), 78.);
                self.transport_bar(&mut shell(ui, bar, "bar"), &visible);
                resize_edges(ui, all);
            });
        if was_cinema && !self.pc.cinema && ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        self.playlist_dialog(ctx);
        self.overlays(ctx);
    }
}

fn resize_edges(ui: &Ui, all: Rect) {
    if ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    use egui::ResizeDirection::*;
    let Some(p) = ui.ctx().pointer_hover_pos() else {
        return;
    };
    let (x, y) = (p.x - all.left(), p.y - all.top());
    let w = all.width();
    let h = all.height();
    let (dir, cursor) = match (x < 6., x > w - 6., y < 6., y > h - 6.) {
        (true, _, true, _) => (NorthWest, egui::CursorIcon::ResizeNwSe),
        (_, true, _, true) => (SouthEast, egui::CursorIcon::ResizeNwSe),
        (true, _, _, true) => (SouthWest, egui::CursorIcon::ResizeNeSw),
        (_, true, true, _) => (NorthEast, egui::CursorIcon::ResizeNeSw),
        (true, _, _, _) => (West, egui::CursorIcon::ResizeHorizontal),
        (_, true, _, _) => (East, egui::CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (North, egui::CursorIcon::ResizeVertical),
        (_, _, _, true) => (South, egui::CursorIcon::ResizeVertical),
        _ => return,
    };
    ui.ctx().set_cursor_icon(cursor);
    if ui.input(|i| i.pointer.primary_pressed()) {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}
