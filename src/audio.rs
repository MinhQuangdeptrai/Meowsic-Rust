use crate::{
    eq::{EqParams, EqSource, Gains},
    loudness::{LoudnessParams, LoudnessSource},
};
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};
use std::sync::Arc;
use std::{error::Error, fs::File, path::Path, time::Duration};

use crate::youtube::progressive::{Buffered, Clock};
use rodio::cpal::{
    self,
    traits::{DeviceTrait, HostTrait},
};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;

// Keep the queue and decoder alive when Windows replaces a render endpoint.
// Only one device consumes this queue at a time.
#[derive(Clone)]
struct Output(Arc<Mutex<rodio::queue::SourcesQueueOutput>>);
impl Iterator for Output {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        self.0.lock().unwrap().next()
    }
}
impl Source for Output {
    fn current_span_len(&self) -> Option<usize> {
        self.0.lock().unwrap().current_span_len()
    }
    fn channels(&self) -> std::num::NonZero<u16> {
        self.0.lock().unwrap().channels()
    }
    fn sample_rate(&self) -> std::num::NonZero<u32> {
        self.0.lock().unwrap().sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
pub const DEFAULT_VOLUME: f32 = 0.25;

// The UI stores knob position. Apply the curve just once, at the mixer boundary.
pub fn gain(position: f32) -> f32 {
    position.clamp(0., 1.).powi(2)
}
pub struct Playback {
    output: Output,
    player: Player,
    clock: Option<Clock>,
}
impl std::ops::Deref for Playback {
    type Target = Player;
    fn deref(&self) -> &Player {
        &self.player
    }
}
impl Playback {
    pub fn get_pos(&self) -> Duration {
        self.clock.as_ref().map_or_else(
            || self.player.get_pos(),
            |c| c.position().div_f32(self.player.speed()),
        )
    }
    pub fn buffering(&self) -> bool {
        self.clock.as_ref().is_some_and(Clock::waiting)
    }
    pub fn stream_error(&self) -> Option<String> {
        self.clock.as_ref().and_then(Clock::error)
    }
}
#[derive(Default)]
pub struct Audio {
    pub player: Option<Playback>,
    pub duration: Option<Duration>,
    sink: Option<MixerDeviceSink>,
    pub preferred: String,
    pub devices: Vec<(String, String)>,
    pub active: String,
    pub reconnect: bool,
    failed: Arc<AtomicBool>,
    endpoint: String,
    checked: Option<Instant>,
    eq: Arc<EqParams>,
    loudness: Arc<LoudnessParams>,
}

impl Audio {
    pub fn refresh_output(
        &mut self,
        preferred: &str,
        settings: bool,
    ) -> Result<(), Box<dyn Error>> {
        let changed = self.preferred != preferred;
        self.preferred = preferred.to_owned();
        if self.sink.is_none() && !settings && !self.reconnect {
            return Ok(());
        }
        if !changed
            && !self.reconnect
            && self
                .checked
                .is_some_and(|t| t.elapsed() < Duration::from_millis(1600))
        {
            return Ok(());
        }
        self.checked = Some(Instant::now());
        let host = cpal::default_host();
        if settings {
            self.devices = host
                .output_devices()?
                .filter_map(|d| {
                    Some((
                        d.id().ok()?.to_string(),
                        d.description().ok()?.name().to_owned(),
                    ))
                })
                .collect();
        }
        let device = self.device(&host)?;
        if self.sink.is_none() && !self.reconnect {
            self.active = device.description()?.name().to_owned();
            return Ok(());
        }
        if self.reconnect
            || self.failed.load(Ordering::Acquire)
            || self.endpoint != device.id()?.to_string()
        {
            self.reconnect = false;
            self.connect(device)?;
        }
        Ok(())
    }
    fn device(&self, host: &cpal::Host) -> Result<cpal::Device, Box<dyn Error>> {
        if !self.preferred.is_empty()
            && let Ok(id) = self.preferred.parse()
            && let Some(d) = host.device_by_id(&id)
        {
            return Ok(d);
        }
        host.default_output_device()
            .ok_or_else(|| "Windows chưa có thiết bị phát âm thanh khả dụng".into())
    }
    fn connect(&mut self, device: cpal::Device) -> Result<(), Box<dyn Error>> {
        let id = device.id()?.to_string();
        let name = device.description()?.name().to_owned();
        let failed = Arc::new(AtomicBool::new(false));
        let flag = failed.clone();
        let mut sink = DeviceSinkBuilder::from_device(device)?
            .with_error_callback(move |_| flag.store(true, Ordering::Release))
            .open_sink_or_fallback()?;
        sink.log_on_drop(false);
        self.sink = Some(sink);
        if let Some(p) = &self.player {
            self.sink.as_ref().unwrap().mixer().add(p.output.clone());
        }
        self.active = name;
        self.endpoint = id;
        self.failed = failed;
        Ok(())
    }
    pub fn effects(&self, enabled: bool, gains: &Gains, normalize: bool) {
        self.eq.set(enabled, gains, true);
        self.loudness.set_enabled(normalize);
    }
    pub fn change_speed(&self, rate: f32) -> Result<(), rodio::source::SeekError> {
        if let Some(p) = &self.player {
            let old = p.speed();
            let at = p.get_pos().mul_f32(old);
            p.set_speed(rate);
            if let Err(e) = p.try_seek(at.div_f32(rate)) {
                p.set_speed(old);
                return Err(e);
            }
        }
        Ok(())
    }
    pub fn load(
        &mut self,
        path: &Path,
        volume: f32,
        start: Duration,
        speed: f32,
    ) -> Result<(), Box<dyn Error>> {
        let source = Decoder::try_from(File::open(path)?)?;
        self.attach(source, None, volume, start, speed)
    }
    pub fn online(
        &mut self,
        track: &crate::online::Preview,
        volume: f32,
        speed: f32,
    ) -> Result<(), Box<dyn Error>> {
        if let Some(media) = &track.direct {
            let (source, clock) = Buffered::start(media.clone());
            self.attach(source, Some(clock), volume, Duration::ZERO, speed)
        } else if let Some(media) = &track.stream {
            let (source, clock) = Buffered::start(media.clone());
            self.attach(source, Some(clock), volume, Duration::ZERO, speed)
        } else {
            self.load(&track.path, volume, Duration::ZERO, speed)
        }
    }
    fn attach<S: Source + Send + 'static>(
        &mut self,
        source: S,
        clock: Option<Clock>,
        volume: f32,
        start: Duration,
        speed: f32,
    ) -> Result<(), Box<dyn Error>> {
        let duration = source.total_duration();
        if self.sink.is_none() || self.failed.load(Ordering::Acquire) {
            self.connect(self.device(&cpal::default_host())?)?;
        }
        let (player, queue) = Player::new();
        let output = Output(Arc::new(Mutex::new(queue)));
        self.sink.as_ref().unwrap().mixer().add(output.clone());
        player.pause();
        player.set_speed(speed);
        player.set_volume(gain(volume));
        let equalized = EqSource::new(source, self.eq.clone());
        player.append(LoudnessSource::new(equalized, self.loudness.clone()));
        if !start.is_zero() {
            player.try_seek(start.div_f32(speed))?;
        }
        self.duration = duration;
        self.player = Some(Playback {
            player,
            clock,
            output,
        });
        self.player.as_ref().unwrap().play();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "needs a real Windows output device and MEOWSIC_TEST_WAV"]
    fn playback_probe() {
        let mut audio = Audio::default();
        let path = std::env::var_os("MEOWSIC_TEST_WAV").unwrap();
        audio
            .load(Path::new(&path), 0.01, Duration::from_secs(1), 1.)
            .unwrap();
        let p = audio.player.as_ref().unwrap();
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        wait(600);
        audio.effects(true, &[2.; 10], true);
        assert!(p.get_pos().as_millis() > 1100);
        p.pause();
        wait(100);
        let paused = p.get_pos();
        wait(180);
        assert_eq!(paused, p.get_pos());
        p.play();
        p.try_seek(Duration::from_secs(2)).unwrap();
        wait(300);
        println!(
            "pause={:?}, after seek={:?}, duration={:?}",
            paused,
            p.get_pos(),
            audio.duration
        );
        assert!((2050..3000).contains(&p.get_pos().as_millis()));
        audio.refresh_output("", true).unwrap();
        println!(
            "Windows output: {} / {} available",
            audio.active,
            audio.devices.len()
        );
        let id = audio.endpoint.clone();
        let before = audio.player.as_ref().unwrap().get_pos();
        audio.reconnect = true;
        audio.refresh_output(&id, true).unwrap();
        wait(180);
        assert!(audio.player.as_ref().unwrap().get_pos() > before);
        audio.change_speed(2.).unwrap();
        wait(250);
        let p = audio.player.as_ref().unwrap();
        let media = p.get_pos().mul_f32(p.speed());
        println!("2x media position: {media:?}");
        assert!((2650..3750).contains(&media.as_millis()));
    }
    #[test]
    fn missing_file_does_not_open_device() {
        let mut audio = Audio::default();
        assert!(audio.load(Path::new(""), 0.1, Duration::ZERO, 1.).is_err());
        assert!(audio.sink.is_none());
    }
}
#[test]
fn volume_curve_is_quiet_and_monotonic() {
    assert_eq!(gain(0.), 0.);
    assert_eq!(gain(DEFAULT_VOLUME), 0.0625);
    assert_eq!(gain(0.5), 0.25);
    assert_eq!(gain(1.), 1.);
    assert!((0..100).all(|i| gain(i as f32 / 100.) < gain((i + 1) as f32 / 100.)));
}
