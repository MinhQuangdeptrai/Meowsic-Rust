use super::*;
use crate::{clock, overlay::Obs};
impl Meowsic {
    pub(super) fn overlays(&mut self, ctx: &egui::Context) {
        if let Err(e) = self
            .pc
            .settings
            .island
            .sync(&mut self.prefs.island, self.smoke)
        {
            self.prefs.island = false;
            self.error = format!("Không mở được Rustamic. {e}");
        }
        if self.prefs.island {
            ctx.request_repaint_after(Duration::from_secs(2));
        }
        if !self.prefs.obs {
            self.pc.settings.obs = None;
            return;
        }
        let (title, artist, _) = self.track_info();
        let pos = self.position();
        let duration = self.audio.duration.unwrap_or_default();
        let playing = self.audio.player.as_ref().is_some_and(|p| !p.is_paused());
        let color = self
            .pc
            .previous_color
            .unwrap_or_else(|| theme::accent(false));
        let state = &mut self.pc.settings;
        if state.obs.is_none() {
            match Obs::start() {
                Ok(server) => state.obs = Some(server),
                Err(e) => {
                    self.error = format!("Không mở được OBS trên cổng 18462. {e}");
                    self.prefs.obs = false;
                    state.preview = false;
                }
            }
        }
        if let Some(server) = &mut state.obs {
            let time = if self.prefs.obs_remaining {
                format!("−{}", clock(duration.saturating_sub(pos).as_secs()))
            } else {
                clock(pos.as_secs())
            };
            let ratio = (pos.as_secs_f32() / duration.as_secs_f32().max(0.01)).clamp(0., 1.);
            server.publish(
                serde_json::json!({
                    "title":title,"artist":artist,"time":time,"progress":ratio*100.,
                    "hide":self.prefs.obs_hide&&!playing,"style":self.prefs.obs_style,
                    "color":format!("#{:02x}{:02x}{:02x}",color.r(),color.g(),color.b()),
                    "cover":self.art.texture.as_ref().map(|t|format!("{:?}",t.id()))
                })
                .to_string(),
                &self.art,
            );
            if std::mem::take(&mut state.preview) {
                ctx.open_url(egui::OpenUrl::new_tab(crate::overlay::URL));
            }
        }
    }
}
