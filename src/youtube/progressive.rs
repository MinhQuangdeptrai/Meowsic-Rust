//! YouTube fragmented AAC. Parse sidx once; random access starts at the
//! corresponding moof without traversing the preceding media data.
use super::{Stream, playback::Remote};
use rodio::{Decoder, Source};
use std::{
    collections::VecDeque,
    io::{self, Read, Seek},
    num::NonZero,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};
const BLOCK: u64 = 192 * 1024;
const MAX_BLOCKS: usize = 106; // under 20 MiB per track, up to 12 tracks
struct Index {
    header: usize,
    points: Vec<(Duration, u64)>,
    duration: Duration,
}
fn u32be(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}
impl Index {
    fn parse(data: &[u8], size: u64) -> Option<Self> {
        let mut at = 0;
        while at + 8 <= data.len() {
            let bytes = u32be(data, at)? as usize;
            if bytes < 8 {
                return None;
            }
            let end = at.checked_add(bytes)?;
            let item = data.get(at..end)?;
            if &item[4..8] == b"sidx" {
                let timescale = u32be(item, 16)?;
                if timescale == 0 {
                    return None;
                }
                let (offset, base) = match item[8] {
                    0 => (u32be(item, 24)? as u64, 32),
                    1 => (u64::from_be_bytes(item.get(28..36)?.try_into().ok()?), 40),
                    _ => return None,
                };
                let mut pos = (end as u64).checked_add(offset)?;
                let count = u32be(item, base - 4)? as usize & 0xffff;
                if count == 0 || base + 12 * count > bytes {
                    return None;
                }
                let mut ticks = 0u64;
                let time = |v: u64| Duration::from_secs_f64(v as f64 / timescale as f64);
                let mut points = Vec::with_capacity(count);
                for n in 0..count {
                    let entry = base + n * 12;
                    let len = u32be(item, entry)?;
                    let span = u32be(item, entry + 4)?;
                    if len < 8 || len >> 31 != 0 || span == 0 {
                        return None;
                    }
                    points.push((time(ticks), pos));
                    pos = pos.checked_add(len as u64)?;
                    if pos > size {
                        return None;
                    }
                    ticks += span as u64;
                }
                if time(ticks) > Duration::from_secs(7 * 86400) {
                    return None;
                }
                return Some(Self {
                    header: end,
                    points,
                    duration: time(ticks),
                });
            }
            at = end;
        }
        None
    }
    fn locate(&self, t: Duration) -> (Duration, u64) {
        self.points[self
            .points
            .partition_point(|(time, _)| *time <= t)
            .saturating_sub(1)]
    }
}
#[test]
fn index_checks_bounds_and_fragment_times() {
    let mut atom = [0u8; 56];
    atom[4..8].copy_from_slice(b"sidx");
    for (at, value) in [
        (0, 56u32),
        (16, 1000),
        (28, 2),
        (32, 100),
        (36, 1000),
        (44, 100),
        (48, 1000),
    ] {
        atom[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }
    let index = Index::parse(&atom, 256).unwrap();
    assert_eq!(
        index.locate(Duration::from_millis(999)),
        (Duration::ZERO, 56)
    );
    assert_eq!(
        index.locate(Duration::from_secs(1)),
        (Duration::from_secs(1), 156)
    );
    assert!(Index::parse(&atom[..55], 256).is_none());
    assert!(Index::parse(&atom, 255).is_none());
    atom[32] = 0x80;
    assert!(Index::parse(&atom, 256).is_none());
}
pub(crate) struct Track {
    index: Index,
    initial: Arc<[u8]>,
    remote: Mutex<Remote>,
    dir: Arc<tempfile::TempDir>,
    cache: Mutex<VecDeque<u64>>,
    bytes: AtomicU64,
    pub size: u64,
    channels: NonZero<u16>,
    rate: NonZero<u32>,
}
impl Track {
    pub fn open(
        id: &str,
        kind: Stream,
        cancel: &AtomicBool,
        dir: Arc<tempfile::TempDir>,
    ) -> Result<Option<Arc<Self>>, String> {
        let mut remote = Remote::open(kind, id, cancel)?;
        let size = remote.size;
        let first = remote
            .range(0, BLOCK.min(size), cancel)
            .map_err(|e| e.to_string())?;
        let Some(index) = Index::parse(&first, size) else {
            return Ok(None);
        };
        let first: Arc<[u8]> = first.into();
        let mut d = decoder(io::Cursor::new(first.clone()))?;
        d.next().ok_or("Không đọc được âm thanh đầu bài")?;
        Ok(Some(Arc::new(Self {
            index,
            bytes: AtomicU64::new(first.len() as u64),
            initial: first,
            remote: Mutex::new(remote),
            dir,
            cache: Mutex::new(VecDeque::new()),
            size,
            channels: d.channels(),
            rate: d.sample_rate(),
        })))
    }
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }
    pub fn cache_limit(&self) -> u64 {
        self.size.min(MAX_BLOCKS as u64 * BLOCK)
    }
    pub fn duration(&self) -> Duration {
        self.index.duration
    }
    fn block(&self, i: u64, cancel: &AtomicBool) -> io::Result<Arc<[u8]>> {
        if i == 0 {
            return Ok(self.initial.clone());
        }
        let path = self.dir.path().join(i.to_string());
        let start = i * BLOCK;
        let end = (start + BLOCK).min(self.size);
        // Only decoder workers take this lock. Serializes loads for the same cache entry.
        let mut remote = self.remote.lock().unwrap();
        if let Ok(data) = std::fs::read(&path)
            && data.len() as u64 == end - start
        {
            return Ok(data.into());
        }
        let data = remote.range(start, end, cancel)?;
        if std::fs::write(&path, &data).is_ok() {
            let mut cache = self.cache.lock().unwrap();
            if !cache.contains(&i) {
                cache.push_back(i);
                self.bytes.fetch_add(end - start, Ordering::Relaxed);
            }
            while cache.len() >= MAX_BLOCKS {
                let old = cache.pop_front().unwrap();
                let _ = std::fs::remove_file(self.dir.path().join(old.to_string()));
                self.bytes
                    .fetch_sub(BLOCK.min(self.size - old * BLOCK), Ordering::Relaxed);
            }
        }
        Ok(data.into())
    }
}
fn decoder<R: Read + Seek + Send + Sync + 'static>(r: R) -> Result<Decoder<R>, String> {
    Decoder::builder()
        .with_data(r)
        .with_hint("m4a")
        .with_seekable(false)
        .build()
        .map_err(|_| "Không mở được luồng AAC".into())
}
struct Input {
    track: Arc<Track>,
    control: Arc<Control>,
    epoch: u64,
    header: usize,
    at: u64,
    block: u64,
    bytes: Arc<[u8]>,
}
impl Seek for Input {
    fn seek(&mut self, _: io::SeekFrom) -> io::Result<u64> {
        Err(io::ErrorKind::Unsupported.into())
    }
}
impl Read for Input {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() || self.control.stale(self.epoch) {
            return Ok(0);
        }
        if self.header < self.track.index.header {
            let n = out.len().min(self.track.index.header - self.header);
            out[..n].copy_from_slice(&self.track.initial[self.header..self.header + n]);
            self.header += n;
            return Ok(n);
        }
        if self.at >= self.track.size {
            return Ok(0);
        }
        let i = self.at / BLOCK;
        if self.block != i {
            self.bytes = self
                .track
                .block(i, &self.control.stop)
                .inspect_err(|e| self.control.fail(self.epoch, e.to_string()))?;
            self.block = i;
        }
        let start = (self.at % BLOCK) as usize;
        let n = out.len().min(self.bytes.len() - start);
        out[..n].copy_from_slice(&self.bytes[start..start + n]);
        self.at += n as u64;
        Ok(n)
    }
}
// Keep network reads, AAC decoding and disk I/O off both the UI and mixer.
// Each seek invalidates queued PCM. Temporary silence never advances the media clock.
#[derive(Default)]
struct Queue {
    blocks: VecDeque<Vec<f32>>,
    target: Duration,
    done: bool,
    error: Option<String>,
}
#[derive(Default)]
pub(crate) struct Control {
    epoch: AtomicU64,
    stop: AtomicBool,
    buffering: AtomicBool,
    queue: Mutex<Queue>,
    position: AtomicU64,
}
impl Control {
    pub(crate) fn fail(&self, epoch: u64, e: String) {
        let mut q = self.queue.lock().unwrap();
        if !self.stale(epoch) {
            q.error = Some(e);
        }
    }
    pub(crate) fn stale(&self, epoch: u64) -> bool {
        self.stop.load(Ordering::Acquire) || self.epoch.load(Ordering::Acquire) != epoch
    }
}
#[derive(Clone)]
pub(crate) struct Clock(Arc<Control>);
impl Clock {
    pub fn position(&self) -> Duration {
        Duration::from_micros(self.0.position.load(Ordering::Acquire))
    }
    pub fn waiting(&self) -> bool {
        self.0.buffering.load(Ordering::Relaxed)
    }
    pub fn error(&self) -> Option<String> {
        self.0.queue.lock().unwrap().error.clone()
    }
}
impl StreamTrack for Track {
    fn format(&self) -> (NonZero<u16>, NonZero<u32>, Duration) {
        (self.channels, self.rate, self.duration())
    }
    fn decode(
        self: &Arc<Self>,
        target: Duration,
        control: Arc<Control>,
        epoch: u64,
    ) -> Result<(Box<dyn Iterator<Item = f32>>, Duration), String> {
        let (base, at) = self.index.locate(target);
        Ok((
            Box::new(decoder(Input {
                track: self.clone(),
                control,
                epoch,
                header: 0,
                at,
                block: 0,
                bytes: self.initial.clone(),
            })?),
            base,
        ))
    }
}
pub(crate) trait StreamTrack: Send + Sync + 'static {
    fn format(&self) -> (NonZero<u16>, NonZero<u32>, Duration);
    fn decode(
        self: &Arc<Self>,
        target: Duration,
        control: Arc<Control>,
        epoch: u64,
    ) -> Result<(Box<dyn Iterator<Item = f32>>, Duration), String>;
}
fn produce<T: StreamTrack>(
    track: &Arc<T>,
    c: &Arc<Control>,
    epoch: u64,
    target: Duration,
) -> Result<(), String> {
    let (channels, rate, duration) = track.format();
    if target >= duration {
        return Ok(());
    }
    let control = c.clone();
    let (mut source, base) = track.decode(target, control, epoch)?;
    let hz = rate.get() as usize;
    let ch = channels.get() as usize;
    let skip = ((target - base).as_secs_f64() * hz as f64).round() as usize * ch;
    if skip > 0 && source.nth(skip - 1).is_none() {
        return Err("Không đọc được đoạn cần tua.".into());
    }
    let mut sent = 0usize;
    loop {
        if c.stale(epoch) {
            return Ok(());
        }
        // Up to four seconds of decoded PCM. Pause also bounds network read-ahead.
        if c.queue.lock().unwrap().blocks.len() >= 4 * hz / 1024 {
            std::thread::sleep(Duration::from_millis(12));
            continue;
        }
        let mut samples = Vec::with_capacity(1024 * ch);
        samples.extend(source.by_ref().take(1024 * ch));
        if samples.is_empty() {
            let played = Duration::from_secs_f64(sent as f64 / (hz * ch) as f64);
            if target + played + Duration::from_millis(250) < duration {
                return Err("Luồng nhạc dừng sớm. Hãy chọn lại bài.".into());
            }
            return Ok(());
        }
        let mut q = c.queue.lock().unwrap();
        if c.stale(epoch) {
            return Ok(());
        }
        sent += samples.len();
        q.blocks.push_back(samples);
    }
}
pub(crate) struct Buffered {
    control: Arc<Control>,
    channels: NonZero<u16>,
    rate: NonZero<u32>,
    duration: Duration,
    samples: Vec<f32>,
    at: usize,
    silence: usize,
    remainder: u64,
}
impl Buffered {
    pub fn start<T: StreamTrack>(track: Arc<T>) -> (Self, Clock) {
        let (channels, rate, duration) = track.format();
        let control = Arc::new(Control::default());
        control.buffering.store(true, Ordering::Relaxed);
        let source = Self {
            control: control.clone(),
            channels,
            rate,
            duration,
            samples: vec![],
            at: 0,
            silence: 0,
            remainder: 0,
        };
        let c = control.clone();
        std::thread::spawn(move || {
            while !c.stop.load(Ordering::Acquire) {
                let epoch = c.epoch.load(Ordering::Acquire);
                let target = c.queue.lock().unwrap().target;
                let result = produce(&track, &c, epoch, target);
                {
                    let mut q = c.queue.lock().unwrap();
                    if c.stale(epoch) {
                        continue;
                    }
                    if let Err(e) = result {
                        q.error.get_or_insert(e);
                    }
                    q.done = true;
                }
                while !c.stale(epoch) {
                    std::thread::sleep(Duration::from_millis(15));
                }
            }
        });
        (source, Clock(control))
    }
}
impl Drop for Buffered {
    fn drop(&mut self) {
        self.control.stop.store(true, Ordering::Release);
    }
}
impl Iterator for Buffered {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.silence > 0 {
            self.silence -= 1;
            return Some(0.);
        }
        if self.at >= self.samples.len() {
            let mut q = self.control.queue.lock().unwrap();
            if let Some(samples) = q.blocks.pop_front() {
                self.samples = samples;
                self.at = 0;
                self.control.buffering.store(false, Ordering::Relaxed);
            } else if q.done {
                return None;
            } else {
                self.control.buffering.store(true, Ordering::Relaxed);
                self.silence = 128 * self.channels.get() as usize - 1;
                return Some(0.);
            }
        }
        let sample = self.samples[self.at];
        self.at += 1;
        if self.at == self.samples.len() {
            let scaled = self.at as u64 * 1_000_000 + self.remainder;
            let divisor = self.rate.get() as u64 * self.channels.get() as u64;
            let us = scaled / divisor;
            self.remainder = scaled % divisor;
            self.control.position.fetch_add(us, Ordering::Release);
        }
        Some(sample)
    }
}
impl Source for Buffered {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> NonZero<u16> {
        self.channels
    }
    fn sample_rate(&self) -> NonZero<u32> {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        Some(self.duration)
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        let pos = pos.min(self.duration);
        let mut q = self.control.queue.lock().unwrap();
        *q = Queue {
            target: pos,
            ..Default::default()
        };
        self.control
            .position
            .store(pos.as_micros() as u64, Ordering::Release);
        self.control.buffering.store(true, Ordering::Relaxed);
        self.control.epoch.fetch_add(1, Ordering::Release);
        self.samples.clear();
        self.at = 0;
        self.silence = 0;
        self.remainder = 0;
        Ok(())
    }
}
#[test]
#[ignore = "YouTube indexed AAC ranges"]
fn progressive_probe() {
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let now = std::time::Instant::now();
    let track = Track::open("hSqkYC4BeKc", Stream::Audio, &AtomicBool::new(false), dir)
        .unwrap()
        .unwrap();
    let (mut pcm, clock) = Buffered::start(track.clone());
    for at in [0, 1800, 5] {
        if at != 0 {
            pcm.try_seek(Duration::from_secs(at)).unwrap();
        }
        let mut peak = 0.0f32;
        while clock.position()
            < Duration::from_millis(at * 1000 + if at == 5 { 24000 } else { 1200 })
        {
            for _ in 0..2048 {
                peak = peak.max(
                    pcm.next()
                        .unwrap_or_else(|| panic!("error {:?}", clock.error()))
                        .abs(),
                );
            }
            if clock.waiting() {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(now.elapsed().as_secs() < 60);
        }
        println!(
            "t={at} {:?} peak={peak} received={} of {} {:?}",
            clock.position(),
            track.bytes(),
            track.size,
            now.elapsed()
        );
        assert!(peak > 0.00001 && track.bytes() < track.size / 10);
    }
}
