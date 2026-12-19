use eframe::egui::{self, Color32 as C};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub name: String,
    pub output: String,
    pub dynamic: bool,
    pub color: [u8; 3],
    pub font: usize,
    pub weight: usize,
    pub density: usize,
    pub shape: usize,
    pub backdrop: bool,
    pub wallpaper: Option<std::path::PathBuf>,
    pub glow: bool,
    pub offset: bool,
    pub align: usize,
    pub reduce: bool,
    pub saver: bool,
    pub scale: u32,
    pub lyrics: bool,
    pub autoplay: bool,
    pub discovery: u8,
    pub learn_mood: bool,
    pub speed: usize,
    pub quality: usize,
    pub data_saver: bool,
    pub folders: Vec<std::path::PathBuf>,
    pub island: bool,
    pub obs: bool,
    pub obs_style: usize,
    pub obs_hide: bool,
    pub obs_remaining: bool,
    pub manifest: String,
    pub check_updates: bool,
}
pub const RATES: [f32; 8] = [0.5, 0.75, 1., 1.15, 1.25, 1.5, 1.75, 2.];
impl Default for Preferences {
    fn default() -> Self {
        Self {
            name: "Khách".into(),
            output: String::new(),
            dynamic: true,
            color: [255, 65, 94],
            font: 0,
            weight: 2,
            density: 1,
            shape: 0,
            backdrop: false,
            wallpaper: None,
            glow: true,
            offset: false,
            align: 1,
            reduce: false,
            saver: false,
            scale: 100,
            lyrics: true,
            autoplay: true,
            discovery: 40,
            learn_mood: true,
            speed: 2,
            quality: 0,
            data_saver: false,
            folders: vec![],
            island: false,
            obs: false,
            obs_style: 0,
            obs_hide: false,
            obs_remaining: true,
            manifest: String::new(),
            check_updates: false,
        }
    }
}
impl Preferences {
    pub fn normalize(&mut self) {
        self.discovery = self.discovery.min(100);
        self.speed = self.speed.min(RATES.len() - 1);
        self.scale = self.scale.clamp(70, 140);
        self.shape = self.shape.min(3);
        self.font = self.font.min(2);
        self.weight = self.weight.min(2);
        self.density = self.density.min(2);
        self.align = self.align.min(2);
        self.quality = self.quality.min(2);
        self.obs_style = self.obs_style.min(4);
    }
    pub fn radius(&self, side: f32) -> u8 {
        (side * [0.17, 0.31, 0., 0.5][self.shape]).min(255.).round() as u8
    }
    pub fn height(&self, queue: bool) -> f32 {
        [48., 58., 72.][self.density] - if queue { 4. } else { 0. }
    }
    pub fn accent(&self, art: Option<C>, light: bool) -> C {
        let [r, g, b] = self.color;
        let base = if self.dynamic {
            art.unwrap_or_else(|| crate::theme::accent(light))
        } else {
            C::from_rgb(r, g, b)
        };
        let [r, g, b, _] = base.to_array();
        let y = 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32;
        if light && y > 126. {
            let f = 126. / y;
            return C::from_rgb(
                (r as f32 * f) as u8,
                (g as f32 * f) as u8,
                (b as f32 * f) as u8,
            );
        }
        if !light && y < 94. {
            return C::from_rgb(
                r.saturating_add((94. - y) as u8),
                g.saturating_add((94. - y) as u8),
                b.saturating_add((94. - y) as u8),
            );
        }
        base
    }
    pub fn paint(&self, ui: &mut egui::Ui, color: C) {
        let style = ui.style_mut();
        let v = &mut style.visuals;
        v.hyperlink_color = color;
        v.selection.stroke.color = color;
        v.selection.bg_fill = C::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            if v.dark_mode { 40 } else { 28 },
        );
        style.animation_time = if self.saver || self.reduce { 0. } else { 0.16 };
    }
}

#[test]
fn dynamic_accent_and_fixed_override() {
    let mut p = Preferences::default();
    assert_ne!(
        p.accent(Some(C::GREEN), false),
        p.accent(Some(C::BLUE), false)
    );
    p.dynamic = false;
    assert_eq!(
        p.accent(Some(C::GREEN), false),
        p.accent(Some(C::BLUE), false)
    );
    p.speed = 100;
    p.scale = 999;
    p.normalize();
    assert_eq!(p.scale, 140);
    assert!(p.speed < RATES.len());
}
