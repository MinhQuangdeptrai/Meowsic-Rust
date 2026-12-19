use super::*;
use listening::{Model, Outcome::*};
fn video(id: &str, title: &str, artist: &str) -> Video {
    serde_json::from_value(serde_json::json!({"id":id,"title":title,"artist":artist,"source":"YouTube","duration":"3:20"})).unwrap()
}
const NOW: u64 = 1_700_000_000;
#[test]
fn saved_playlist_and_likes_feed_profile_and_respect_opt_out() {
    let ctx = eframe::egui::Context::default();
    let mut db = Library::new(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let a = video("abcdefghijk", "Chuyện cũ", "Chillies");
    db.save_video(&a).unwrap();
    db.toggle(&a.url()).unwrap();
    let path = PathBuf::from("PrivateArtist - Track.mp3");
    db.import(std::slice::from_ref(&path)).unwrap();
    let id = db.create_with_song("List", path.to_str().unwrap()).unwrap();
    db.membership(id, &a.url(), true).unwrap();
    let mut app = crate::Meowsic::from_library(&ctx, db).unwrap();
    assert!(app.reco.profile.liked.contains(&a.url()));
    assert!(app.reco.profile.stats.contains_key("privateartist"));
    assert!(
        !app.reco
            .profile
            .queries(0, None)
            .iter()
            .any(|q| q.contains("privateartist"))
    );
    app.prefs.learn_mood = false;
    app.reco.reset(&app.db);
    app.sync_profile();
    assert!(app.reco.profile.cold());
    assert!(app.reco.profile.liked.is_empty());
    assert_eq!(app.db.member_count(id).unwrap(), 2);
    assert!(app.db.songs().unwrap()[0].1);
}

#[test]
fn pc_reference_session() {
    // Golden outputs from PC buildTasteProfile and rankAndMixRecommendations,
    // fixed time and rng() = 0. Native source priors disabled for comparison.
    let seed = video("a", "Thì Thôi Acoustic", "Chillies");
    let a = Song::video(&seed);
    let b = Song::video(&video("b", "Mùa đông Ballad", "Bảo Anh"));
    let c = Song::video(&video("c", "Đôi mắt Remix", "Tiên Tiên"));
    let mut m = Model::default();
    m.record(c, NOW - 120, Early, None);
    m.record(b.clone(), NOW - 60, Complete, None);
    m.record(a.clone(), NOW, Complete, None);
    m.edges.clear();
    let p = Profile::build(
        &m,
        std::slice::from_ref(&a),
        &[a.clone(), b.clone()],
        &[vec![a.clone(), b]],
        NOW,
        0,
    );
    assert_eq!(p.top, ["chillies", "bảo anh"]);
    assert_eq!(p.genres, ["acoustic", "indie_alternative", "ballad"]);
    assert!((p.strength - 0.42340444).abs() < 0.00001);
    assert_eq!(p.intent.mood, Some(Mood::Calm as usize));
    assert_eq!(p.explore, 0.35);
    assert!((p.stats["chillies"].mean - 0.846).abs() < 0.001);
    assert!((p.stats["bảo anh"].ucb - 0.947).abs() < 0.001);
    let rows = [
        video("1", "Một ngày Acoustic", "Chillies"),
        video("2", "Tình ca Ballad", "Bảo Anh"),
        video("3", "Chân trời EDM", "Tiên Tiên"),
        video("4", "Đêm xanh Indie", "Vũ"),
        video("5", "Đôi mắt Remix", "Tiên Tiên"),
        video("6", "Nắng mai Piano", "Hà Anh Tuấn"),
        video("7", "Cơn mưa Acoustic", "Hoàng Dũng"),
    ];
    let ids = |root, mood| {
        p.online(&rows, root, mood, 40, |_, _| Candidate::default())
            .into_iter()
            .map(|v| v.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(None, None), ["1", "2", "7", "6", "4", "3"]);
    assert_eq!(ids(Some(&seed), None), ["1", "7", "6", "2", "4", "3"]);
    assert_eq!(
        ids(None, Some(Mood::Upbeat)),
        ["3", "4", "2", "1", "7", "6"]
    );
}
#[test]
fn routine_and_negative_signals_expire() {
    let mut m = Model::default();
    for i in (1..4).rev() {
        let v = video(&i.to_string(), &format!("Bản nhạc {i}"), "Artist");
        m.record(
            Song::video(&v),
            NOW - i * 86400,
            Complete,
            Some(Mood::Focus),
        );
    }
    let build = |t| Profile::build(&m, &[], &[], &[], t, 25200);
    let p = build(NOW);
    assert_eq!(p.intent.mood, Some(Mood::Focus as usize));
    assert_eq!(build(NOW + 43200).intent.mood, None);
    assert_eq!(build(NOW + 91 * 86400).intent.mood, None);
    for i in 4..6 {
        m.record(
            Song::video(&video(&i.to_string(), &format!("Remix {i}"), "Other")),
            NOW,
            Early,
            None,
        );
    }
    let p = Profile::build(&m, &[], &[], &[], NOW, 25200);
    assert!(p.disliked.contains("other"));
    let remix = video("9", "Điệu nhảy Remix", "Different");
    let f = Features::new(&Song::video(&remix));
    assert!(p.intent.score(&remix.url(), &f, None).2);
    assert!(!p.intent.score(&remix.url(), &f, Some(Mood::Upbeat)).2);
    let p = Profile::build(&m, &[], &[], &[], NOW + 2701, 25200);
    assert!(p.blocked.is_empty());
}
#[test]
fn playlist_and_meaningful_transitions_link_artists() {
    let mut m = Model::default();
    let a = Song::video(&video("1", "First", "Alpha"));
    let b = Song::video(&video("2", "Second", "Beta"));
    let c = Song::video(&video("3", "Third", "Gamma"));
    m.record(a.clone(), NOW - 60, Complete, None);
    m.record(c.clone(), NOW - 55, Early, None);
    m.record(b.clone(), NOW, Late, None);
    assert_eq!(m.edges, [("alpha".into(), "beta".into(), 1)]);
    let p = Profile::build(&m, &[], &[], &[vec![a.clone(), b.clone(), c]], NOW, 0);
    assert!(p.alpha > 0.);
    assert!(p.co_listen(&Features::new(&b)) > 0.);
    assert!(!p.queries(0, None).is_empty());
}
#[test]
fn dedup_and_noise_do_not_erase_different_parts() {
    let p = Profile::default();
    let mut rows = [
        video("1", "Cơn mưa ngang qua", "Artist"),
        video("2", "Cơn mưa ngang qua (Official MV)", "Other"),
        video("3", "Trailer dài", "Other"),
        video("4", "Bài hát 2", "Other"),
        video("5", "Bài hát 21", "Other"),
        video("6", "Clip", "Other"),
    ];
    rows[5].duration = "0:35".into();
    let out = p.online(&rows, None, None, 40, |_, _| Candidate::default());
    assert_eq!(out.len(), 3);
    assert!(out.iter().all(|v| matches!(v.id.as_str(), "1" | "4" | "5")));
}
