use eframe::egui::{self, Color32, Context, Image, TextureHandle, Ui};

pub fn window() -> egui::IconData {
    let image = image::load_from_memory(include_bytes!("../assets/window.png"))
        .expect("embedded Meowsic window icon")
        .into_rgba8();
    egui::IconData {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    }
}

// The original artwork is stored as coverage masks so it can follow both themes.
pub struct Icon(&'static str, &'static [u8]);

macro_rules! icons {
    ($($name:ident: $file:literal),* $(,)?) => {
        $(pub const $name: Icon = Icon($file, include_bytes!(concat!("../assets/", $file, ".png")));)*
        #[test]
        fn embedded_icons_decode() {
            let ctx = Context::default();
            for icon in [$($name),*] {
                let texture = icon.texture(&ctx, 24.);
                assert_eq!(texture.size()[0], 24, "{}", icon.0);
                assert_eq!(texture.id(), icon.texture(&ctx, 24.).id());
            }
            let app = window();
            assert_eq!((app.width, app.height, app.rgba.len()), (64, 64, 64 * 64 * 4));
        }
    };
}

icons! {
    CAT: "icon_near_tittle",
    HOME: "home_icon",
    HISTORY: "clock",
    QUEUE: "queue_icon",
    LYRICS: "lyrics_button",
    PASTE: "paste_icon",
    IMPORT: "offline_button",
    PREVIOUS: "previous_button",
    PLAY: "play_button",
    PAUSE: "pause_button",
    NEXT: "next_button",
    VOLUME: "volume_button",
    SHUFFLE: "shuffle_button",
    REPEAT: "loop_button",
    SETTINGS: "setting_icon",
}

impl Icon {
    fn texture(&self, ctx: &Context, width: f32) -> TextureHandle {
        let pixels_wide = (width * ctx.pixels_per_point()).round().max(1.) as u32;
        let id = egui::Id::new(("meowsic_icon", self.0, pixels_wide));
        if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
            return texture;
        }
        let mask = image::load_from_memory(self.1)
            .expect(self.0)
            .resize(pixels_wide, u32::MAX, image::imageops::FilterType::Lanczos3)
            .into_luma8();
        let size = [mask.width() as usize, mask.height() as usize];
        let pixels = egui::ColorImage::new(
            size,
            mask.into_raw()
                .into_iter()
                .map(Color32::from_white_alpha)
                .collect(),
        );
        let texture = ctx.load_texture(self.0, pixels, egui::TextureOptions::LINEAR);
        ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
        texture
    }

    pub fn image(&self, ui: &Ui, width: f32) -> Image<'static> {
        let texture = self.texture(ui.ctx(), width);
        let size = texture.size_vec2();
        Image::new((texture.id(), size * (width / size.x))).tint(ui.visuals().strong_text_color())
    }
}
