use crate::library::{Library, Session};
use std::path::Path;

// Only called with the in-memory smoke database and a fresh temporary directory.
pub fn populate(
    db: &mut Library,
    dir: &Path,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut paths = vec![dir.join("Một chiều đi qua thành phố khi những ngọn đèn vừa lên.wav")];
    for n in 2..=26 {
        paths.push(dir.join(format!("Giai điệu mùa hè · {n:02}.wav")));
    }
    let first = &paths[0];
    std::fs::write(
        first.with_extension("lrc"),
        "[00:00]Tiếng mưa trước hiên\n[00:12]Đường về qua phố nhỏ\n[00:19]Mây trôi ngang trời\n[00:26]Chiều buông trên mái nhà",
    )?;
    let cover = image::RgbImage::from_fn(576, 576, |x, y| {
        let (x, y) = (x as f32 / 6., y as f32 / 6.);
        if (x - 48.).powi(2) + (y - 39.).powi(2) < 23. * 23. {
            image::Rgb([255, 213, 130])
        } else {
            image::Rgb([182 - y as u8, 60 + x as u8, 118 + y as u8])
        }
    });
    cover.save(first.with_extension("png"))?;
    db.import(&paths)?;
    db.toggle(first.to_str().unwrap())?;
    let playlist = db.create("Những ngày mưa trên thành phố")?;
    for path in &paths[..4] {
        db.membership(playlist, path.to_str().unwrap(), true)?;
    }
    let songs = db.songs()?;
    db.save_session(
        &songs,
        &Session {
            queue: (0..songs.len()).collect(),
            current: Some(0),
            position_ms: 14_000,
            duration_ms: 180_000,
            volume: 0.25,
        },
    )?;
    Ok(())
}

#[test]
fn compact_library_navigation_and_reopen() {
    use crate::{Meowsic, View, egui};
    use eframe::App;
    use egui::{Event, Pos2, Rect, pos2, vec2};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.db");
    let open = || Library::new(rusqlite::Connection::open(&path).unwrap()).unwrap();
    let mut db = open();
    populate(&mut db, dir.path()).unwrap();
    let ctx = egui::Context::default();
    let mut app = Meowsic::from_library(&ctx, db).unwrap();
    let mut frame = eframe::Frame::_new_kittest();
    let mut draw = |app: &mut Meowsic, events| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 460.))),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| app.update(ctx, &mut frame)).shapes
    };
    let mut click = |app: &mut Meowsic, label: &str| {
        // egui measures new popup areas on their first frame.
        draw(app, vec![]);
        let shapes = draw(app, vec![]);
        let pos = shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == label
                        || (label == "Những ngày mưa" && t.galley.text().starts_with(label)) =>
                {
                    let rect = t.visual_bounding_rect().intersect(s.clip_rect);
                    rect.is_positive().then(|| rect.center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing visible {label}"));
        for pressed in [true, false] {
            draw(
                app,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        pressed,
                        button: egui::PointerButton::Primary,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
    };
    click(&mut app, "Thư viện");
    assert!(app.view == View::Library);
    click(&mut app, "Yêu thích");
    assert!(app.view == View::Favourites);
    click(&mut app, "Khám phá");
    assert!(app.view == View::Picks);
    click(&mut app, "Chọn tâm trạng");
    click(&mut app, "Thư giãn");
    assert_eq!(app.listener.suggestion(), Some(crate::mood::Mood::Calm));
    click(&mut app, "Cài đặt");
    for mode in [
        crate::theme::Mode::Light,
        crate::theme::Mode::Dark,
        crate::theme::Mode::Glass,
    ] {
        click(&mut app, mode.label());
        assert_eq!(app.db.appearance().unwrap(), mode);
    }
    click(&mut app, "Playlist");
    click(&mut app, "Những ngày mưa");
    assert!(matches!(app.view, View::Playlist(_)));
    assert_eq!(app.members, [0, 1, 2, 3]);
    click(&mut app, "Hàng đợi");
    assert!(app.view == View::Queue);
    let shapes = draw(
        &mut app,
        vec![
            Event::PointerMoved(pos2(430., 290.)),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., -540.),
                modifiers: Default::default(),
            },
        ],
    );
    let has_row = |shapes: &[egui::epaint::ClippedShape], name: &str| {
        shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == name))
    };
    assert!(has_row(&shapes, "Giai điệu mùa hè · 02"));
    for _ in 0..30 {
        draw(&mut app, vec![]);
    }
    assert!(has_row(&draw(&mut app, vec![]), "Giai điệu mùa hè · 11"));
    let mut press = |app: &mut Meowsic, key: egui::Key| {
        for pressed in [true, false] {
            draw(
                app,
                vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                }],
            );
        }
    };
    press(&mut app, egui::Key::F);
    assert!(app.pc.cinema);
    press(&mut app, egui::Key::L);
    assert!(!app.prefs.lyrics);
    press(&mut app, egui::Key::Escape);
    assert!(!app.pc.cinema);
    app.on_exit();
    drop(app);
    let restored = Meowsic::from_library(&egui::Context::default(), open()).unwrap();
    assert_eq!(restored.mode, crate::theme::Mode::Glass);
    assert!(!restored.prefs.lyrics);
    assert_eq!(restored.queue.len(), 26);
    assert_eq!(restored.resume.as_secs(), 14);
}
