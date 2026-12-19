//! Conservative Vietnamese music hints for automatic queues. Providers return
//! titles and channel names, not a reliable audio language or genre.
use crate::lyrics::{key, song_query};
use unicode_normalization::UnicodeNormalization;

fn vietnamese_text(s: &str) -> bool {
    // Do not classify foreign names like Beyoncé or José from a lone acute accent.
    if s.chars()
        .any(|c| matches!(c, 'ă' | 'đ' | 'ơ' | 'ư' | 'ĩ' | 'ũ' | 'ạ'..='ỹ'))
    {
        return true;
    }
    // Match whole words, including titles uploaded without tone marks.
    let mut hits = 0;
    for word in s.split(|c: char| !c.is_alphanumeric()) {
        if matches!(
            word,
            "vpop"
                | "việt"
                | "yêu"
                | "buồn"
                | "nhớ"
                | "mưa"
                | "tình"
                | "nhạc"
                | "hát"
                | "có"
                | "bên"
                | "đôi"
                | "nhé"
                | "không"
                | "ngày"
                | "đêm"
        ) {
            return true;
        }
        if matches!(
            word,
            "anh"
                | "em"
                | "yeu"
                | "khong"
                | "mot"
                | "minh"
                | "nho"
                | "buon"
                | "nhung"
                | "nguoi"
                | "nhac"
                | "cua"
                | "nay"
                | "ngay"
                | "tinh"
                | "khi"
                | "cho"
                | "mat"
                | "troi"
                | "mua"
                | "roi"
                | "nhu"
                | "chung"
                | "nang"
                | "chua"
                | "nha"
                | "nhau"
                | "biet"
        ) {
            hits += 1;
        }
    }
    hits >= 2 || s.contains("v-pop") || s.contains("viet nam")
}

pub fn matches(title: &str, artist: &str) -> bool {
    let normalized: String = title.to_lowercase().nfkc().collect();
    // A translation label or the uploader of a subtitled video is not evidence
    // about the original recording.
    let channel = artist.to_lowercase();
    if [
        "vietsub",
        "viet sub",
        "phụ đề việt",
        "lời dịch",
        "us-uk",
        "usuk",
        "us uk",
    ]
    .iter()
    .any(|tag| normalized.contains(tag) || channel.contains(tag))
    {
        return false;
    }
    // YouTube localizes the collaborator count even on foreign releases.
    let artist = artist
        .trim_end_matches(" người khác")
        .rsplit_once(" và ")
        .filter(|(_, n)| artist.ends_with(" người khác") && n.parse::<usize>().is_ok())
        .map_or(artist, |(channel, _)| channel);
    let (name, band) = song_query(&normalized, artist);
    let band: String = band.to_lowercase().nfkc().collect();
    vietnamese_text(name)
        || vietnamese_text(&band)
        || matches!(
            key(&band).as_str(),
            "sontungmtp"
                | "hoaminzy"
                | "bichphuong"
                | "hoangdung"
                | "hieuthuhai"
                | "mytam"
                | "chillies"
                | "tlinh"
                | "wrenevans"
                | "hoangthuylinh"
                | "vstra"
                | "dangrangto"
                | "obito"
                | "lowg"
                | "rptmck"
                | "soobin"
                | "binz"
                | "phanmanhquynh"
        )
}

#[test]
fn recognises_vietnamese_music_without_accepting_subtitles() {
    for (name, band) in [
        ("Đại Lộ Mặt Trời", "Chillies"),
        ("NOI NAY CO ANH", "Son Tung M-TP"),
        ("Em Cua Ngay Hom Qua", "Channel"),
        ("Chạy Ngay Đi".nfd().collect::<String>().as_str(), "Singer"),
        ("Waiting for you", "Vũ. - Topic"),
        ("Exit Sign", "HIEUTHUHAI - Topic"),
    ] {
        assert!(matches(name, band), "{name}");
    }
    for (name, band) in [
        ("[Vietsub] Yellow | Lời Việt", "Nhạc Hay"),
        ("Perfect", "Ed Sheeran"),
        ("ROSÉ & Bruno Mars - APT.", "ROSÉ"),
        ("Halo", "Beyoncé"),
        ("Yellow", "Coldplay và 3 người khác"),
        ("Em Beihold - Numb Little Bug", "Em Beihold"),
    ] {
        assert!(!matches(name, band), "{name}");
    }
}
