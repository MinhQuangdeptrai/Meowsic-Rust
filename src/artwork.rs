use eframe::egui::{self, ColorImage, TextureHandle};
use lofty::prelude::{Accessor, TaggedFileExt};
use std::{io::Cursor, path::Path, sync::mpsc};

#[derive(Default)]
struct Tags {
    title: String,
    artist: String,
    cover: Option<ColorImage>,
    palette: Option<(egui::Color32, ColorImage)>,
}
pub(crate) fn decode(data: &[u8], side: u32) -> Option<ColorImage> {
    if data.len() > 12 * 1024 * 1024 {
        return None;
    }
    let mut r = image::ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(6000);
    limits.max_image_height = Some(6000);
    limits.max_alloc = Some(96 * 1024 * 1024);
    r.limits(limits);
    let original = r.decode().ok()?;
    let mut img = if original.width().max(original.height()) > side {
        original
            .resize(side, side, image::imageops::FilterType::Lanczos3)
            .to_rgba8()
    } else {
        original.to_rgba8()
    };
    trim_bars(&mut img);
    Some(ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    ))
}
// Trim paired, nearly black letterbox or pillarbox strips. Require a clear
// transition on both sides to avoid zooming in on naturally dark artwork.
fn trim_bars(img: &mut image::RgbaImage) {
    for horizontal in [true, false] {
        let (w, h) = img.dimensions();
        let (span, depth) = if horizontal { (w, h) } else { (h, w) };
        if depth < 32 || span < 32 {
            continue;
        }
        let dark = |i: u32| {
            let lit = (0..span)
                .filter(|&j| {
                    let p = if horizontal {
                        img.get_pixel(j, i)
                    } else {
                        img.get_pixel(i, j)
                    };
                    p[3] < 240 || p[0].max(p[1]).max(p[2]) > 23
                })
                .take((span / 40 + 1) as usize)
                .count();
            lit <= (span / 40) as usize
        };
        let a = (0..depth / 3).take_while(|&i| dark(i)).count() as u32;
        let b = (0..depth / 3).take_while(|&i| dark(depth - 1 - i)).count() as u32;
        if a.min(b) < 2 || a.max(b) >= depth / 3 || a.abs_diff(b) > 2.max(depth / 50) {
            continue;
        }
        let pad = 1;
        *img = if horizontal {
            image::imageops::crop_imm(img, 0, a + pad, w, h - a - b - 2 * pad).to_image()
        } else {
            image::imageops::crop_imm(img, a + pad, 0, w - a - b - 2 * pad, h).to_image()
        };
    }
}
#[test]
fn cover_removes_paired_bars_only() {
    let mut img = image::RgbaImage::from_fn(480, 360, |_, y| {
        if (45..315).contains(&y) {
            image::Rgba([25, 67, 91, 255])
        } else {
            image::Rgba([5, 5, 5, 255])
        }
    });
    trim_bars(&mut img);
    assert_eq!(img.dimensions(), (480, 268));
    assert!(img.pixels().all(|p| p[2] == 91));
    let mut dark = image::RgbaImage::from_pixel(96, 96, image::Rgba([0, 0, 0, 255]));
    trim_bars(&mut dark);
    assert_eq!(dark.dimensions(), (96, 96));
}
const PLAYING_SIZE: u32 = 1280;
fn read(path: &Path, side: u32) -> Tags {
    let mut tags = Tags::default();
    if let Ok(file) = lofty::read_from_path(path) {
        if let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) {
            tags.title = tag.title().unwrap_or_default().into_owned();
            tags.artist = tag.artist().unwrap_or_default().into_owned();
            tags.cover = tag.pictures().iter().find_map(|p| decode(p.data(), side));
        }
    }
    if tags.cover.is_none() {
        tags.cover = [
            path.with_extension("jpg"),
            path.with_extension("png"),
            path.with_file_name("cover.jpg"),
            path.with_file_name("folder.jpg"),
        ]
        .iter()
        .find_map(|p| {
            let f = std::fs::File::open(p).ok()?;
            let mut data = Vec::new();
            use std::io::Read;
            f.take(12 * 1024 * 1024 + 1).read_to_end(&mut data).ok()?;
            decode(&data, side)
        });
    }
    if side == PLAYING_SIZE {
        tags.palette = tags.cover.as_ref().map(palette);
    }
    tags
}
#[derive(Default)]
pub struct Artwork {
    pub title: String,
    pub artist: String,
    pub image: Option<std::sync::Arc<egui::ColorImage>>,
    pub texture: Option<TextureHandle>,
    pub palette: Option<(egui::Color32, TextureHandle)>,
    pending: Option<mpsc::Receiver<Tags>>,
}
impl Artwork {
    pub fn online(&mut self, video: &crate::youtube::Video, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        *self = Self {
            title: video.title.clone(),
            artist: video.artist.clone(),
            pending: Some(rx),
            ..Default::default()
        };
        let video = video.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let cover = video.image(PLAYING_SIZE);
            let palette = cover.as_ref().map(palette);
            if tx
                .send(Tags {
                    title: video.title,
                    artist: video.artist,
                    cover,
                    palette,
                })
                .is_ok()
            {
                ctx.request_repaint();
            }
        });
    }
    pub fn request(&mut self, path: &Path, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        *self = Self {
            pending: Some(rx),
            ..Default::default()
        };
        let path = path.to_owned();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            if tx.send(read(&path, PLAYING_SIZE)).is_ok() {
                ctx.request_repaint();
            }
        });
    }
    pub fn update(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.pending else {
            return;
        };
        match rx.try_recv() {
            Ok(tags) => {
                self.palette = tags.palette.map(|(accent, bg)| {
                    (
                        accent,
                        ctx.load_texture("backdrop", bg, egui::TextureOptions::LINEAR),
                    )
                });
                self.image = tags.cover.map(std::sync::Arc::new);
                self.title = tags.title;
                self.artist = tags.artist;
                self.texture = self
                    .image
                    .clone()
                    .map(|c| ctx.load_texture("current cover", c, egui::TextureOptions::LINEAR));
                self.pending = None;
            }
            Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }
}
// Decode visible rows on one worker. Limit jobs and textures when scrolling long lists.
type ThumbnailJob = (usize, std::path::PathBuf, Option<crate::youtube::Video>);
pub struct Thumbnails {
    jobs: mpsc::SyncSender<ThumbnailJob>,
    results: mpsc::Receiver<(usize, Option<ColorImage>)>,
    pending: std::collections::HashSet<usize>,
    cache: std::collections::VecDeque<(usize, Option<TextureHandle>)>,
}
impl Thumbnails {
    pub fn new(ctx: egui::Context) -> Self {
        let (jobs, rx) = mpsc::sync_channel::<ThumbnailJob>(24);
        let (tx, results) = mpsc::channel();
        std::thread::spawn(move || {
            for (id, path, video) in rx {
                let cover = match video {
                    Some(v) => v.image(144),
                    None => read(&path, 144).cover,
                };
                if tx.send((id, cover)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            jobs,
            results,
            pending: Default::default(),
            cache: Default::default(),
        }
    }
    pub fn poll(&mut self, ctx: &egui::Context) {
        for (id, image) in self.results.try_iter() {
            self.pending.remove(&id);
            self.cache.push_front((
                id,
                image.map(|c| ctx.load_texture("cover thumb", c, egui::TextureOptions::LINEAR)),
            ));
            self.cache.truncate(96);
        }
    }
    pub fn get(
        &mut self,
        id: usize,
        path: &Path,
        video: Option<&crate::youtube::Video>,
    ) -> Option<TextureHandle> {
        if let Some(pos) = self.cache.iter().position(|entry| entry.0 == id) {
            let item = self.cache.remove(pos).unwrap();
            self.cache.push_front(item);
            return self.cache[0].1.clone();
        }
        if !self.pending.contains(&id)
            && self
                .jobs
                .try_send((id, path.to_owned(), video.cloned()))
                .is_ok()
        {
            self.pending.insert(id);
        }
        None
    }
}
#[test]
fn cover_limits_and_colour() {
    assert!(decode(b"not a cover", 512).is_none());
    let mut buf = Cursor::new(Vec::new());
    image::RgbImage::from_pixel(1024, 512, image::Rgb([255, 0, 0]))
        .write_to(&mut buf, image::ImageFormat::Png)
        .unwrap();
    let img = decode(buf.get_ref(), 512).unwrap();
    assert_eq!(img.size, [512, 256]);
    assert_eq!(img.pixels[0], egui::Color32::RED);
}

// Use the PC theme's saturation/lightness score, sampling a small copy off the UI thread.
pub(crate) fn cover_colors(cover: &ColorImage) -> (egui::Color32, image::RgbImage) {
    const N: usize = 48;
    let mut rgb = image::RgbImage::new(N as u32, N as u32);
    let mut best = -1.0;
    let mut accent = crate::theme::accent(false);
    for (x, y, pixel) in rgb.enumerate_pixels_mut() {
        let p = cover[(
            x as usize * cover.width() / N,
            y as usize * cover.height() / N,
        )];
        let channels = [p.r(), p.g(), p.b()];
        *pixel = image::Rgb(channels);
        if x % 4 != 0 || p.a() < 128 {
            continue;
        }
        let values = channels.map(|c| c as f32 / 255.);
        let max = values.into_iter().fold(0.0, f32::max);
        let min = values.into_iter().fold(1.0, f32::min);
        let l = (max + min) / 2.;
        if !(0.14..=0.88).contains(&l) || max == min {
            continue;
        }
        let sat = (max - min) / (1. - (2. * l - 1.).abs());
        let score = sat * 1.4 + 1. - (l - 0.52).abs();
        if score > best {
            best = score;
            let light = l.clamp(0.56, 0.72);
            let span = sat.clamp(0.42, 0.78) * (1. - (2. * light - 1.).abs());
            let [r, g, b] =
                values.map(|c| ((light + (c - l) * span / (max - min)) * 255.).round() as u8);
            accent = egui::Color32::from_rgb(r, g, b);
        }
    }
    (accent, rgb)
}
fn palette(cover: &ColorImage) -> (egui::Color32, ColorImage) {
    let (accent, rgb) = cover_colors(cover);
    let n = rgb.height();
    let mut bg = image::imageops::blur(&rgb, 3.0);
    for (_, y, pixel) in bg.enumerate_pixels_mut() {
        let t = y as f32 / (n - 1) as f32;
        let opacity = 0.25 * (1. - t) + 0.04 * t;
        for (c, base) in pixel.0.iter_mut().zip([18., 24., 32.]) {
            *c = (*c as f32 * opacity + base * (1. - opacity) * (1. - 0.5 * t)) as u8;
        }
    }
    (
        accent,
        ColorImage::from_rgb([n as usize, n as usize], bg.as_raw()),
    )
}
pub(crate) fn fill_uv(size: egui::Vec2, frame: egui::Vec2) -> egui::Rect {
    let scale = (frame.x / size.x).max(frame.y / size.y).max(f32::EPSILON);
    egui::Rect::from_center_size(egui::pos2(0.5, 0.5), frame / scale / size)
}
#[test]
#[ignore = "optional screenshot fixture"]
fn screenshot_bars() {
    let Some(path) = std::env::var_os("MEOWSIC_COVER_FIXTURE") else {
        return;
    };
    let mut img = image::open(path)
        .unwrap()
        .crop_imm(150, 64, 420, 506)
        .to_rgba8();
    trim_bars(&mut img);
    println!("Trimmed screenshot area: {:?}", img.dimensions());
    assert!((373..=385).contains(&img.height()));
}
