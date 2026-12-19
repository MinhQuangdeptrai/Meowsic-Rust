//! Muted H.264 pictures. Rodio remains the only audio clock.
mod index;
use crate::youtube::{self, Stream};
use eframe::egui::{self, ColorImage};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

pub struct Video {
    pub id: String,
    cancel: Arc<AtomicBool>,
    time: mpsc::SyncSender<u64>,
    frames: mpsc::Receiver<Result<(u64, ColorImage), String>>,
    pub texture: Option<egui::TextureHandle>,
    pub error: Option<String>,
    pub timestamp: Option<u64>,
}
impl Drop for Video {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl Video {
    pub fn start(ctx: &egui::Context, id: String, small: bool) -> Self {
        let (time, requests) = mpsc::sync_channel(1);
        let (out, frames) = mpsc::sync_channel(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let state = Self {
            id: id.clone(),
            cancel: cancel.clone(),
            time,
            frames,
            texture: None,
            error: None,
            timestamp: None,
        };
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                let kind = if small {
                    Stream::SmallVideo
                } else {
                    Stream::Video
                };
                let (mut data, size) = youtube::stream(kind, &id, &cancel, 256 * 1024 * 1024)?;

                let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
                let path = dir.path().join("cinema.mp4");
                let mut dest = std::fs::File::create(&path).map_err(|e| e.to_string())?;
                if std::io::copy(&mut data, &mut dest).map_err(|_| "Không thể tải video")? != size
                {
                    return Err("Video chưa tải đủ".into());
                }
                drop(dest);
                if cancel.load(Ordering::Relaxed) {
                    return Ok(());
                }
                index::prepare(&path).map_err(|e| e.to_string())?;
                decode(&path, requests, &out, &ctx, &cancel)
                    .map_err(|e| format!("Không giải mã được video · {e}"))
            })();
            if let Err(e) = result {
                let _ = out.send(Err(e));
                ctx.request_repaint();
            }
        });
        state
    }
    pub fn update(&mut self, ctx: &egui::Context, position: Duration, playing: bool, saver: bool) {
        match self.frames.try_recv() {
            Ok(Ok((at, frame))) => {
                self.timestamp = Some(at);
                if let Some(tex) = &mut self.texture {
                    tex.set(frame, egui::TextureOptions::LINEAR)
                } else {
                    self.texture =
                        Some(ctx.load_texture("Cinema", frame, egui::TextureOptions::LINEAR));
                }
            }
            Ok(Err(e)) => self.error = Some(e),
            _ => {}
        }
        if self.error.is_some() {
            return;
        }
        let ms = position.as_millis() as u64;
        if self.timestamp.is_none_or(|t| t.abs_diff(ms) > 23) {
            let _ = self.time.try_send(ms);
        }
        if playing && self.texture.is_some() {
            ctx.request_repaint_after(Duration::from_millis(if saver { 64 } else { 30 }));
        }
    }
}

fn decode(
    path: &std::path::Path,
    requests: mpsc::Receiver<u64>,
    out: &mpsc::SyncSender<Result<(u64, ColorImage), String>>,
    ctx: &egui::Context,
    out_is_cancelled: &AtomicBool,
) -> windows::core::Result<()> {
    use windows::{
        Win32::{Media::MediaFoundation::*, System::Com::*},
        core::{GUID, HSTRING, PROPVARIANT},
    };
    const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    struct Mf;
    impl Drop for Mf {
        fn drop(&mut self) {
            unsafe {
                let _ = MFShutdown();
            }
        }
    }
    // SAFETY: COM and MF stay on this worker. Locks never cross a frame boundary.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _com = Com;
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let _mf = Mf;
        let mut opts = None;
        MFCreateAttributes(&mut opts, 1)?;
        let opts = opts.unwrap();
        opts.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &opts)?;
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        reader.SetCurrentMediaType(VIDEO, None, &kind)?;
        let format = reader.GetCurrentMediaType(VIDEO)?;
        let size = format.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (w, h) = ((size >> 32) as usize, size as u32 as usize);
        if !(1..=4096).contains(&w) || !(1..=2160).contains(&h) {
            return Err(windows::core::Error::from_hresult(
                windows::Win32::Foundation::E_INVALIDARG,
            ));
        }
        let stride = format
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .unwrap_or((w * 4) as u32) as i32;
        let pitch = stride.unsigned_abs() as usize;
        let mut previous = None::<u64>;

        for target in requests {
            if previous.is_some_and(|t| target.abs_diff(t) < 21) {
                continue;
            }
            if previous.is_none_or(|t| target.abs_diff(t) > 650 || target + 55 < t)
                && (previous.is_some() || target > 650)
            {
                reader.SetCurrentPosition(
                    &GUID::zeroed(),
                    &PROPVARIANT::from((target * 10_000) as i64),
                )?;
            }
            loop {
                if out_is_cancelled.load(Ordering::Relaxed) {
                    return Ok(());
                }
                let (mut flags, mut pts, mut frame) = (0, 0, None);
                reader.ReadSample(
                    VIDEO,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut pts),
                    Some(&mut frame),
                )?;

                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    if target == 0 {
                        return Err(windows::core::Error::from_hresult(
                            windows::Win32::Foundation::E_FAIL,
                        ));
                    }
                    previous = Some(target);
                    break;
                }
                let Some(sample) = frame else { continue };
                let at = (pts.max(0) / 10000) as u64;
                if at + 20 < target {
                    continue;
                }
                let buffer = sample.ConvertToContiguousBuffer()?;
                let (mut raw, mut len) = (std::ptr::null_mut(), 0);
                buffer.Lock(&mut raw, None, Some(&mut len))?;
                if raw.is_null() || pitch < w * 4 || pitch * h > len as usize {
                    buffer.Unlock()?;
                    return Err(windows::core::Error::from_hresult(
                        windows::Win32::Foundation::E_INVALIDARG,
                    ));
                }

                let src = std::slice::from_raw_parts(raw, len as usize);
                let mut pixels = Vec::with_capacity(w * h);
                for y in 0..h {
                    let start = if stride < 0 { h - 1 - y } else { y } * pitch;
                    pixels.extend(
                        src[start..start + w * 4]
                            .chunks_exact(4)
                            .map(|p| egui::Color32::from_rgb(p[2], p[1], p[0])),
                    );
                }
                buffer.Unlock()?;
                previous = Some(at);
                if out.send(Ok((at, ColorImage::new([w, h], pixels)))).is_err() {
                    return Ok(());
                }
                ctx.request_repaint();
                break;
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "YouTube and Windows Media Foundation"]
fn cinema_frames() {
    let ctx = egui::Context::default();
    let mut video = Video::start(&ctx, "jNQXAC9IVRw".into(), true);
    let start = std::time::Instant::now();
    for target in [0, 12_000, 1550] {
        loop {
            video.update(&ctx, Duration::from_millis(target), false, false);
            assert!(video.error.is_none(), "{:?}", video.error);
            if video.timestamp.is_some_and(|t| t.abs_diff(target) < 100) {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(90),
                "timeout {:?}",
                video.timestamp
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        println!(
            "Video {:?}, at {:?} ms",
            video.texture.as_ref().unwrap().size(),
            video.timestamp
        );
    }
}
