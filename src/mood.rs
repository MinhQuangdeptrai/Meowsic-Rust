//! Estimate a current music preference, never a diagnosis. Signals stay in RAM.
use crate::metadata::Info;
use std::{
    path::Path,
    time::{Duration, Instant},
};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mood {
    Calm,
    Blue,
    Upbeat,
    Focus,
    Love,
    Happy,
}
impl Mood {
    pub const ALL: [Self; 6] = [
        Self::Calm,
        Self::Blue,
        Self::Upbeat,
        Self::Focus,
        Self::Love,
        Self::Happy,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Calm => "Thư giãn",
            Self::Blue => "Trầm lắng",
            Self::Upbeat => "Sôi động",
            Self::Focus => "Tập trung",
            Self::Love => "Lãng mạn",
            Self::Happy => "Vui vẻ",
        }
    }
    pub fn mixes(self) -> [&'static str; 6] {
        match self {
            Self::Calm => [
                "Indie chill Việt",
                "Acoustic nhẹ nhàng",
                "Lo-Fi thư giãn",
                "Guitar mộc",
                "Chill bên cửa sổ",
                "R&B chậm",
            ],
            Self::Blue => [
                "Ballad buồn",
                "Indie ngày mưa",
                "Nhạc chữa lành",
                "Piano đêm",
                "Nhạc Trịnh",
                "Tâm sự lúc khuya",
            ],
            Self::Upbeat => [
                "EDM năng lượng",
                "V-Pop remix",
                "Nhạc chạy bộ",
                "Hip-Hop Việt",
                "Dance Pop",
                "Vinahouse",
            ],
            Self::Focus => [
                "Lo-Fi học bài",
                "Piano không lời",
                "Jazz làm việc",
                "Ambient tập trung",
                "Guitar không lời",
                "Study beats",
            ],
            Self::Love => [
                "Nhạc tình Việt",
                "Indie tình yêu",
                "Love songs",
                "Acoustic cho đôi mình",
                "R&B lãng mạn",
                "Bolero tình ca",
            ],
            Self::Happy => [
                "Nhạc vui yêu đời",
                "V-Pop buổi sáng",
                "Happy Pop",
                "Funk vui nhộn",
                "Indie tươi sáng",
                "K-Pop mùa hè",
            ],
        }
    }
}
// Use whole words. "Rap" must not match "photograph" or "trapped".
pub fn classify(text: &str) -> Option<Mood> {
    let lowered: String = text
        .to_lowercase()
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .map(|c| {
            if c == 'đ' {
                'd'
            } else if c.is_alphanumeric() {
                c
            } else {
                ' '
            }
        })
        .collect();
    let words = format!(
        " {} ",
        lowered.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    let has = |list: &[&str]| list.iter().any(|s| words.contains(s));
    use Mood::*;
    if has(&[
        " study ",
        " hoc bai ",
        " tap trung ",
        " focus ",
        " khong loi ",
        " lam viec ",
        " ambient ",
        " concentration ",
    ]) {
        Some(Focus)
    } else if has(&[
        " remix ",
        " edm ",
        " phonk ",
        " nonstop ",
        " vinahouse ",
        " workout ",
        " soi dong ",
        " speed up ",
        " sped up ",
        " dance ",
    ]) {
        Some(Upbeat)
    } else if has(&[
        " buon ",
        " tam trang ",
        " that tinh ",
        " chia tay ",
        " co don ",
        " sad ",
        " heartbreak ",
        " nho em ",
        " nho anh ",
        " ngay mua ",
        " slowed ",
        " melancholy ",
    ]) {
        Some(Blue)
    } else if has(&[
        " vui ",
        " vui ve ",
        " happy ",
        " yeu doi ",
        " tuoi sang ",
        " upbeat ",
        " funk ",
    ]) {
        Some(Happy)
    } else if has(&[
        " chill ",
        " lofi ",
        " lo fi ",
        " thu gian ",
        " nhe nhang ",
        " calm ",
        " relax ",
        " binh yen ",
        " acoustic ",
    ]) {
        Some(Calm)
    } else if has(&[
        " tinh yeu ",
        " yeu em ",
        " yeu anh ",
        " lang man ",
        " love ",
        " romantic ",
        " tinh ca ",
    ]) {
        Some(Love)
    } else if has(&[" ballad ", " bolero ", " nhac trinh "]) {
        Some(Blue)
    } else if has(&[" piano ", " jazz ", " indie ", " guitar "]) {
        Some(Calm)
    } else if has(&[" rap ", " hip hop ", " rock ", " metal ", " house "]) {
        Some(Upbeat)
    } else {
        None
    }
}
pub fn local(path: &Path, info: Option<&Info>) -> Option<Mood> {
    let file = crate::title(path);
    if let Some(i) = info {
        classify(&format!("{} {} {} {file}", i.title, i.genre, i.album))
    } else {
        classify(&file)
    }
}
#[derive(Default)]
pub struct Listener {
    pub choice: Option<Mood>,
    recent: std::collections::VecDeque<(Instant, Mood, i8)>,
    current: Option<Mood>,
    heard: Duration,
    last: Option<Instant>,
    credited: bool,
}
impl Listener {
    pub fn suggestion(&self) -> Option<Mood> {
        if let Some(m) = self.choice {
            return Some(m);
        }
        let mut score = [0i32; 6];
        for (n, (at, m, value)) in self.recent.iter().enumerate() {
            if at.elapsed() < Duration::from_secs(2 * 3600) {
                score[*m as usize] += i32::from(*value) * (12 - n as i32);
            }
        }
        let best = Mood::ALL.into_iter().max_by_key(|&m| score[m as usize])?;
        (score[best as usize] > 0).then_some(best)
    }
    fn add(&mut self, m: Mood, weight: i8) {
        self.recent.push_front((Instant::now(), m, weight));
        self.recent.truncate(12);
    }
    pub fn start(&mut self, mood: Option<Mood>) {
        if let Some(m) = self.current
            && !self.credited
            && (2..12).contains(&self.heard.as_secs())
        {
            self.add(m, -1);
        }
        self.current = mood;
        self.last = Some(Instant::now());
        self.heard = Duration::ZERO;
        self.credited = false;
    }
    pub fn finish(&mut self) {
        self.current = None;
        self.last = None;
    }
    pub fn tick(&mut self, playing: bool, duration: Option<Duration>) -> bool {
        if self.credited || self.current.is_none() {
            return false;
        }
        let now = Instant::now();
        let previous = self.last.replace(now);
        if !playing {
            self.last = None;
            return false;
        }
        // Wall time excludes seeks, pauses and large gaps when the PC sleeps.
        if let Some(t) = previous {
            self.heard += (now - t).min(Duration::from_secs(1));
        }
        let threshold = duration
            .map(|d| d.mul_f32(0.6))
            .unwrap_or(Duration::from_secs(20))
            .clamp(Duration::from_secs(3), Duration::from_secs(20));
        if self.heard >= threshold {
            self.credited = true;
            if let Some(m) = self.current {
                self.add(m, 2);
            }
            return true;
        }
        false
    }
}
#[test]
fn recognizes_descriptions() {
    use Mood::*;
    assert_eq!(classify("𝐏𝐥𝐚𝐲𝐥𝐢𝐬𝐭 indie chill cùng MCK"), Some(Calm));
    assert_eq!(classify("Lo-fi học bài"), Some(Focus));
    assert_eq!(classify("Buồn • REMIX"), Some(Upbeat));
    assert_eq!(classify("Photograph"), None);
    assert_eq!(classify("Nhạc buồn ngày mưa"), Some(Blue));
}
#[test]
fn skips_pauses_repeats_and_manual_choice() {
    use Mood::*;
    let mut l = Listener::default();
    l.start(Some(Calm));
    l.heard = Duration::from_secs(20);
    assert!(!l.tick(false, None));
    assert_eq!(l.suggestion(), None);
    assert!(l.tick(true, None));
    assert_eq!(l.suggestion(), Some(Calm));
    assert!(!l.tick(true, None));
    l.start(Some(Upbeat));
    l.heard = Duration::from_secs(6);
    l.start(Some(Upbeat));
    l.heard = Duration::from_secs(21);
    l.tick(true, None);
    assert_eq!(l.suggestion(), Some(Calm));
    l.start(Some(Upbeat));
    l.heard = Duration::from_secs(21);
    l.tick(true, None);
    assert_eq!(l.suggestion(), Some(Upbeat));
    l.choice = Some(Love);
    assert_eq!(l.suggestion(), Some(Love));
    l.choice = None;
    for (t, _, _) in &mut l.recent {
        *t -= Duration::from_secs(8000);
    }
    assert_eq!(l.suggestion(), None);
}
