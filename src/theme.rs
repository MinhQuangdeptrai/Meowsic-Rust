use eframe::egui::{self, Color32, Stroke, vec2};

pub fn install_fonts(ctx: &egui::Context, p: &crate::preferences::Preferences) {
    let mut fonts = egui::FontDefinitions::default();
    let fallback = fonts.families[&egui::FontFamily::Proportional].clone();
    for (key, bytes) in [
        (
            "regular",
            &include_bytes!("../assets/fonts/BeVietnamPro-Regular.ttf")[..],
        ),
        (
            "medium",
            &include_bytes!("../assets/fonts/BeVietnamPro-Medium.ttf")[..],
        ),
        (
            "bold",
            &include_bytes!("../assets/fonts/BeVietnamPro-Bold.ttf")[..],
        ),
        (
            "extra",
            &include_bytes!("../assets/fonts/BeVietnamPro-ExtraBold.ttf")[..],
        ),
    ] {
        fonts
            .font_data
            .insert(key.into(), egui::FontData::from_static(bytes).into());
        let mut family = fallback.clone();
        family.insert(0, key.into());
        fonts
            .families
            .insert(egui::FontFamily::Name(key.into()), family);
    }
    let alt = if p.font == 1 {
        "segoeui.ttf"
    } else {
        "tahoma.ttf"
    };
    if p.font != 0
        && let Ok(data) = std::fs::read(
            std::path::PathBuf::from(
                std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()),
            )
            .join("Fonts")
            .join(alt),
        )
    {
        fonts
            .font_data
            .insert("alternate".into(), egui::FontData::from_owned(data).into());
        for key in ["regular", "medium"] {
            fonts
                .families
                .get_mut(&egui::FontFamily::Name(key.into()))
                .unwrap()
                .insert(0, "alternate".into());
        }
    }
    let title = fonts.families
        [&egui::FontFamily::Name(["medium", "bold", "extra"][p.weight].into())]
        .clone();
    fonts
        .families
        .insert(egui::FontFamily::Name("extra".into()), title);
    let main = fonts
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap();
    main.insert(0, "regular".into());
    if fonts.font_data.contains_key("alternate") {
        main.insert(0, "alternate".into());
    }
    ctx.set_fonts(fonts);
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[repr(i64)]
pub enum Mode {
    #[default]
    Dark = 0,
    Light = 1,
    Glass = 2,
}
impl Mode {
    pub const ALL: [Self; 3] = [Self::Dark, Self::Light, Self::Glass];
    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Đen",
            Self::Light => "Trắng",
            Self::Glass => "Liquid Glass",
        }
    }
    pub fn base(self) -> Color32 {
        match self {
            Self::Light => Color32::from_rgb(240, 240, 244),
            Self::Dark => Color32::from_rgb(9, 9, 11),
            Self::Glass => Color32::from_rgb(24, 29, 44),
        }
    }
}
pub fn accent(light: bool) -> Color32 {
    if light {
        Color32::from_rgb(207, 18, 58)
    } else {
        Color32::from_rgb(255, 65, 94)
    }
}
pub fn apply(ctx: &egui::Context, mode: Mode) {
    let light = mode == Mode::Light;
    let mut style = (*ctx.style()).clone();
    let mut v = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    let rose = accent(light);
    v.panel_fill = match mode {
        Mode::Light => Color32::WHITE,
        Mode::Dark => Color32::from_rgb(24, 24, 27),
        Mode::Glass => Color32::from_rgba_unmultiplied(16, 18, 29, 142),
    };
    v.window_fill = if light {
        Color32::WHITE
    } else {
        Color32::from_rgb(35, 35, 40)
    };
    v.extreme_bg_color = if light {
        Color32::from_gray(242)
    } else {
        Color32::from_gray(20)
    };
    v.widgets.noninteractive.fg_stroke.color = if light {
        Color32::from_rgb(29, 29, 33)
    } else {
        Color32::from_rgb(246, 246, 249)
    };
    v.weak_text_color = Some(if light {
        Color32::from_rgb(98, 98, 108)
    } else {
        Color32::from_rgb(183, 183, 194)
    });
    v.selection.bg_fill =
        Color32::from_rgba_unmultiplied(rose.r(), rose.g(), rose.b(), if light { 26 } else { 38 });
    v.selection.stroke = Stroke::new(1.0_f32, rose);
    v.hyperlink_color = rose;
    for widget in [
        &mut v.widgets.inactive,
        &mut v.widgets.active,
        &mut v.widgets.hovered,
        &mut v.widgets.open,
    ] {
        widget.corner_radius = 9.into();
    }
    style.visuals = v;
    style.spacing.button_padding = vec2(11., 6.);
    style.spacing.item_spacing = vec2(7., 6.);
    ctx.set_style(style);
}
pub fn capture(ctx: &egui::Context, mode: Mode) -> bool {
    let image = ctx.input(|i| {
        i.events.iter().find_map(|e| {
            if let egui::Event::Screenshot { image, .. } = e {
                Some(image.clone())
            } else {
                None
            }
        })
    });
    let Some(img) = image else {
        return false;
    };
    let path = std::env::current_exe().unwrap().with_file_name(match mode {
        Mode::Light => "meowsic-light.png",
        Mode::Dark => "meowsic.png",
        Mode::Glass => "meowsic-glass.png",
    });
    let data: Vec<_> = img
        .pixels
        .iter()
        .flat_map(|p| p.to_srgba_unmultiplied())
        .collect();
    image::save_buffer(
        path,
        &data,
        img.width() as u32,
        img.height() as u32,
        image::ColorType::Rgba8,
    )
    .unwrap();
    true
}
