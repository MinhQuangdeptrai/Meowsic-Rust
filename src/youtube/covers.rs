use super::{Source, Value, Video};
use eframe::egui::{self, ColorImage, TextureHandle};
use reqwest::{Url, blocking::Client};
use std::{
    io::Read,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::Duration,
};

fn client() -> Option<&'static Client> {
    static CLIENT: OnceLock<Option<Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .https_only(true)
                .timeout(Duration::from_secs(7))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .ok()
        })
        .as_ref()
}
impl Video {
    fn fetch_cover(&self) -> Option<Vec<u8>> {
        let client = client()?;
        let url = match self.source {
            Source::YouTube => format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", self.id),
            Source::SoundCloud if self.thumbnail.is_some() => self.thumbnail.clone()?,
            Source::SoundCloud => {
                let response = client
                    .get("https://soundcloud.com/oembed")
                    .query(&[("format", "json"), ("url", &self.url())])
                    .send()
                    .ok()?
                    .error_for_status()
                    .ok()?;
                let data: Value = serde_json::from_reader(response.take(131072)).ok()?;
                data["thumbnail_url"].as_str()?.to_owned()
            }
            Source::TikTok => self.thumbnail.clone()?,
        };
        let url = Url::parse(&url).ok()?;
        let host = url.host_str()?;
        if ![
            "i.ytimg.com",
            ".sndcdn.com",
            ".tiktokcdn.com",
            ".tiktokcdn-us.com",
            ".tiktokcdn-eu.com",
        ]
        .iter()
        .any(|suffix| host == *suffix || (suffix.starts_with('.') && host.ends_with(suffix)))
        {
            return None;
        }
        download(client, url)
    }
    pub(crate) fn image(&self, side: u32) -> Option<ColorImage> {
        if side >= 320 && self.source == Source::YouTube {
            for variant in ["maxresdefault", "sddefault"] {
                let url = Url::parse(&format!("https://i.ytimg.com/vi/{}/{variant}.jpg", self.id))
                    .ok()?;
                if let Some(bytes) = download(client()?, url)
                    && let Some(img) = crate::artwork::decode(&bytes, side)
                    && img.width() >= 480
                {
                    return Some(img);
                }
            }
        }
        if side >= 320
            && self.source == Source::SoundCloud
            && let Some(s) = &self.thumbnail
            && let Ok(url) = Url::parse(&s.replace("-large.", "-t500x500."))
            && url.host_str().is_some_and(|h| h.ends_with(".sndcdn.com"))
            && let Some(bytes) = download(client()?, url)
            && let Some(img) = crate::artwork::decode(&bytes, side)
        {
            return Some(img);
        }
        if self.source == Source::YouTube {
            return crate::artwork::decode(&self.fetch_cover()?, side);
        }
        let data = self.cover.get_or_init(|| self.fetch_cover()).as_ref()?;
        crate::artwork::decode(data, side)
    }
}
fn download(client: &Client, url: Url) -> Option<Vec<u8>> {
    let response = client.get(url).send().ok()?.error_for_status().ok()?;
    let mut bytes = Vec::new();
    response.take(3_145_729).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 3_145_728 {
        return None;
    }
    Some(bytes)
}

// The discovery grid and the vinyl sleeve both center-crop the same square.
// Keep only visible texels. Cinema obtains a separate full-resolution texture.
fn square(image: ColorImage) -> ColorImage {
    let [w, h] = image.size;
    if w == h {
        return image;
    }
    let side = w.min(h);
    image.region_by_pixels([(w - side) / 2, (h - side) / 2], [side, side])
}
const BATCH: usize = 16;
type LoadedCover = (usize, Option<TextureHandle>, Option<egui::Color32>);
#[derive(Default)]
pub(super) struct Covers {
    ready: Vec<(usize, mpsc::Receiver<LoadedCover>)>,
    requested: std::collections::HashSet<usize>,
    pub tints: Vec<Option<egui::Color32>>,
    pub images: Vec<Option<TextureHandle>>,
}
impl Covers {
    pub fn start(ctx: &egui::Context, rows: &[Video]) -> Self {
        Self::sized(ctx, rows, 192)
    }
    pub fn sized(ctx: &egui::Context, rows: &[Video], side: u32) -> Self {
        let (tx, rx) = mpsc::channel();
        let rows: Arc<[Video]> = rows.to_vec().into();
        let next = Arc::new(AtomicUsize::new(0));
        for _ in 0..rows.len().min(if side >= 320 { 2 } else { 4 }) {
            let (rows, next, tx, ctx) = (rows.clone(), next.clone(), tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = rows.get(i) else { break };
                    let mut tint = None;
                    let texture = item.image(side).map(|image| {
                        let image = if side >= 320 {
                            let image = square(image);
                            tint = Some(crate::artwork::cover_colors(&image).0);
                            image
                        } else {
                            image
                        };
                        ctx.load_texture("search cover", image, egui::TextureOptions::LINEAR)
                    });
                    if tx.send((i, texture, tint)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        }
        Self {
            requested: Default::default(),
            ready: vec![(0, rx)],
            tints: vec![None; rows.len()],
            images: vec![None; rows.len()],
        }
    }
    pub fn append_home(&mut self, ctx: &egui::Context, items: &[Video]) {
        if items.is_empty() {
            return;
        }
        let mut batch = Self::sized(ctx, items, 960);
        let offset = self.images.len();
        self.ready.push((offset, batch.ready.pop().unwrap().1));
        self.images.append(&mut batch.images);
        self.tints.append(&mut batch.tints);
    }
    // Search pages can be long. Only fetch the batches that enter the viewport.
    pub fn request(&mut self, ctx: &egui::Context, rows: &[Video], index: usize) {
        let offset = index / BATCH * BATCH;
        if offset >= rows.len() || self.ready.len() >= 2 || self.requested.contains(&offset) {
            return;
        }
        let end = (offset + BATCH).min(rows.len());
        // Keep the nearest six batches, including batches still being fetched.
        if self.requested.len() >= 6
            && let Some(&far) = self.requested.iter().max_by_key(|&&k| k.abs_diff(offset))
        {
            self.requested.remove(&far);
            self.ready.retain(|(base, _)| *base != far);
            self.images[far..(far + BATCH).min(rows.len())].fill(None);
        }
        self.requested.insert(offset);
        let mut batch = Self::start(ctx, &rows[offset..end]);
        self.ready.push((offset, batch.ready.pop().unwrap().1));
    }
    pub fn grow(&mut self, len: usize) {
        let old = self.images.len();
        // The last batch may have been incomplete when the next page arrived.
        if old % BATCH != 0 {
            self.requested.remove(&(old / BATCH * BATCH));
        }
        self.images.resize(len, None);
        self.tints.resize(len, None);
    }
    pub fn poll(&mut self) {
        self.ready.retain(|(base, rx)| {
            loop {
                match rx.try_recv() {
                    Ok((i, t, tint)) => {
                        self.images[*base + i] = t;
                        self.tints[*base + i] = tint;
                    }
                    Err(mpsc::TryRecvError::Empty) => return true,
                    Err(mpsc::TryRecvError::Disconnected) => return false,
                }
            }
        });
    }
}
#[test]
fn shelf_texture_keeps_center() {
    let mut wide = ColorImage::filled([960, 540], egui::Color32::BLACK);
    wide[(210, 0)] = egui::Color32::WHITE;
    let cropped = square(wide);
    assert_eq!(cropped.size, [540, 540]);
    assert_eq!(cropped[(0, 0)], egui::Color32::WHITE);
}
