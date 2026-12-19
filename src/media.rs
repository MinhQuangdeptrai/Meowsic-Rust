use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use souvlaki::{
    MediaControlEvent as Event, MediaControls, MediaMetadata, MediaPlayback, MediaPosition,
    PlatformConfig, SeekDirection,
};
use std::{sync::mpsc, time::Duration};

pub struct Media {
    controls: MediaControls,
    events: mpsc::Receiver<Event>,
    previous: Option<(
        String,
        String,
        Option<Duration>,
        Option<eframe::egui::TextureId>,
    )>,
    thumbnail: Option<tempfile::NamedTempFile>,
    last: Option<(bool, Duration)>,
}

// Throttle normal playback, but a paused seek may be the last update for a long time.
fn playback_key(playing: bool, at: Duration) -> (bool, Duration) {
    let position = if playing {
        Duration::from_secs(at.as_secs())
    } else {
        at
    };
    (playing, position)
}

impl Media {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Result<Self, String> {
        let RawWindowHandle::Win32(win) = cc.window_handle().map_err(|e| e.to_string())?.as_raw()
        else {
            return Err("Thiếu cửa sổ Win32".into());
        };
        let mut controls = MediaControls::new(PlatformConfig {
            display_name: "Meowsic Rust",
            dbus_name: "meowsic_rust",
            hwnd: Some(win.hwnd.get() as *mut _),
        })
        .map_err(|e| e.to_string())?;
        let (tx, events) = mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        controls
            .attach(move |event| {
                if tx.send(event).is_ok() {
                    ctx.request_repaint();
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            controls,
            events,
            previous: None,
            thumbnail: None,
            last: None,
        })
    }
    fn publish(
        &mut self,
        title: String,
        artist: String,
        duration: Option<Duration>,
        playing: bool,
        at: Duration,
        art: &crate::artwork::Artwork,
    ) -> Result<(), String> {
        let key = (
            title,
            artist,
            duration,
            art.texture.as_ref().map(|t| t.id()),
        );
        if self.previous.as_ref() != Some(&key) {
            let thumbnail = art.image.as_deref().and_then(media_thumbnail);
            let path = thumbnail
                .as_ref()
                .map(|f| format!("file://{}", f.path().display()));
            let meta = |url| MediaMetadata {
                title: Some(&key.0),
                artist: Some(&key.1),
                album: Some(""),
                cover_url: url,
                duration,
            };
            if self.controls.set_metadata(meta(path.as_deref())).is_err() {
                self.controls
                    .set_metadata(meta(None))
                    .map_err(|e| e.to_string())?;
            }
            self.thumbnail = thumbnail;
            self.previous = Some(key);
            self.last = None;
        }
        let key = playback_key(playing, at);
        if self.last != Some(key) {
            let progress = Some(MediaPosition(at));
            self.controls
                .set_playback(if playing {
                    MediaPlayback::Playing { progress }
                } else {
                    MediaPlayback::Paused { progress }
                })
                .map_err(|e| e.to_string())?;
            self.last = Some(key);
        }
        Ok(())
    }
}
// Windows media sessions (including Rustamic) consume a file-backed thumbnail.
// Limit the transfer to a small center crop and release it when the song changes.
fn media_thumbnail(image: &eframe::egui::ColorImage) -> Option<tempfile::NamedTempFile> {
    let [w, h] = image.size;
    let side = w.min(h);
    if side == 0 {
        return None;
    }
    let size = side.min(192);
    let mut file = tempfile::Builder::new().suffix(".png").tempfile().ok()?;
    let thumb = image::RgbaImage::from_fn(size as u32, size as u32, |x, y| {
        let pixel = |n: u32| (n as usize * side + side / 2) / size;
        image::Rgba(
            image[((w - side) / 2 + pixel(x), (h - side) / 2 + pixel(y))].to_srgba_unmultiplied(),
        )
    });
    thumb
        .write_to(file.as_file_mut(), image::ImageFormat::Png)
        .ok()?;
    Some(file)
}
#[test]
fn island_thumbnail_is_bounded_and_temporary() {
    let image = eframe::egui::ColorImage::filled([420, 300], eframe::egui::Color32::WHITE);
    let file = media_thumbnail(&image).unwrap();
    let path = file.path().to_owned();
    assert_eq!(image::image_dimensions(&path).unwrap(), (192, 192));
    drop(file);
    assert!(!path.exists());
}
impl Drop for Media {
    fn drop(&mut self) {
        if let Err(e) = self.controls.detach() {
            eprintln!("Windows media detach failed: {e}");
        }
    }
}
fn seek_target(event: Event, at: Duration, end: Option<Duration>) -> Option<Duration> {
    let target = match event {
        Event::SetPosition(MediaPosition(d)) => d,
        Event::Seek(SeekDirection::Forward) => at.saturating_add(Duration::from_secs(10)),
        Event::Seek(SeekDirection::Backward) => at.saturating_sub(Duration::from_secs(10)),
        _ => return None,
    };
    Some(target.min(end.unwrap_or(Duration::MAX)))
}
impl super::Meowsic {
    pub fn update_media(&mut self, visible: &[usize]) {
        while let Some(event) = self.media.as_ref().and_then(|m| m.events.try_recv().ok()) {
            match event {
                Event::Play => {
                    if self.audio.player.as_ref().is_none_or(|p| p.is_paused()) {
                        self.toggle(visible)
                    }
                }
                Event::Pause | Event::Stop => {
                    if let Some(p) = &self.audio.player {
                        p.pause()
                    }
                }
                Event::Toggle => self.toggle(visible),
                Event::Next => self.step(1),
                Event::Previous => self.step(-1),
                other => {
                    if let Some(p) = &self.audio.player {
                        if let Some(t) =
                            seek_target(other, p.get_pos().mul_f32(self.speed), self.audio.duration)
                        {
                            if let Err(e) = p.try_seek(t.div_f32(self.speed)) {
                                self.error = e.to_string();
                            }
                        }
                    }
                }
            }
        }
        let Some(media) = &mut self.media else {
            return;
        };
        let Some(p) = &self.audio.player else {
            if media.last.take().is_some() {
                let _ = media.controls.set_playback(MediaPlayback::Stopped);
            }
            return;
        };
        let title = if !self.art.title.is_empty() {
            self.art.title.clone()
        } else if let Some(i) = self.current {
            self.saved
                .get(&i)
                .map_or_else(|| super::title(&self.songs[i].0), |v| v.title.clone())
        } else {
            self.preview
                .as_ref()
                .map(|t| t.label.clone())
                .unwrap_or_default()
        };
        if let Err(e) = media.publish(
            title,
            self.art.artist.clone(),
            self.audio.duration,
            !p.is_paused(),
            p.get_pos().mul_f32(self.speed),
            &self.art,
        ) {
            self.error = format!("Điều khiển Windows: {e}");
            self.media = None;
        }
    }
}
#[test]
fn paused_seek_keeps_subsecond_precision() {
    let start = Duration::from_secs(12);
    let target = Duration::from_millis(12_600);
    assert_ne!(playback_key(false, start), playback_key(false, target));
    assert_eq!(playback_key(true, start), playback_key(true, target));
    assert_ne!(playback_key(true, start), playback_key(false, start));
}

#[test]
fn seek_clamps_to_song() {
    let end = Some(Duration::from_secs(30));
    assert_eq!(
        seek_target(
            Event::Seek(SeekDirection::Forward),
            Duration::from_secs(27),
            end
        ),
        end
    );
    assert_eq!(
        seek_target(
            Event::Seek(SeekDirection::Backward),
            Duration::from_secs(3),
            end
        ),
        Some(Duration::ZERO)
    );
}
