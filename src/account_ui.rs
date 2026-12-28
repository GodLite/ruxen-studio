//! Native profile sign-in: the editor shares one direct Roblox OAuth pane with onboarding.

use rustudio_engine::theme;

use crate::app::Editor;
use crate::account::client_snapshot;
pub use crate::account::SessionState;

#[path = "account_destination.rs"]
mod destination;
pub(crate) use destination::Picker;

impl Editor {
    pub fn account_window(&mut self, ctx: &egui::Context) {
        if self.game.account.open {
            self.account_popover(ctx);
        }
        self.roblox_destination_window(ctx);
    }

    /// The account dropdown under the top-right account button.
    fn account_popover(&mut self, ctx: &egui::Context) {
        let screen = ctx.content_rect();
        let w: f32 = 300.0_f32.min((screen.width() - 16.0).max(220.0));
        let button = self.ui_rects.get("account").copied();
        let pos = match button {
            Some(r) => egui::pos2(
                (r.max.x - w).clamp(screen.min.x + 8.0, (screen.max.x - w - 8.0).max(screen.min.x + 8.0)),
                (r.max.y + 6.0).min((screen.max.y - 180.0).max(screen.min.y + 8.0)),
            ),
            None => egui::pos2((screen.max.x - w - 8.0).max(screen.min.x + 8.0), screen.min.y + 44.0),
        };
        let frame = egui::Frame::new()
            .fill(theme::panel_dark())
            .stroke(egui::Stroke::new(1.0, theme::divider()))
            .corner_radius(6.0)
            .shadow(egui::epaint::Shadow {
                offset: [0, 6],
                blur: 18,
                spread: 0,
                color: egui::Color32::from_black_alpha(110),
            });
        let shown = egui::Popup::new(
            egui::Id::new("account_popover"), ctx.clone(), pos, egui::LayerId::background(),
        )
        .kind(egui::PopupKind::Menu)
        .align_alternatives(&[])
        .frame(frame)
        .show(|ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            egui::ScrollArea::vertical()
                .max_height((screen.height() - pos.y - 16.0).max(160.0))
                .show(ui, |ui| self.account_contents(ui));
        })
        .expect("account popup is open");
        // Click outside (not on the button, which toggles) or Esc closes it.
        let outside = ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer.interact_pos().is_some_and(|p| {
                    !shown.response.rect.contains(p) && !button.is_some_and(|b| b.contains(p))
                })
        });
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if outside || esc {
            self.game.account.open = false;
            // Outside-clicks do not cancel an in-flight browser sign-in.
            #[cfg(not(target_arch = "wasm32"))]
            if esc { crate::opencloud_ui::cancel(); }
        }
    }

    fn account_contents(&mut self, ui: &mut egui::Ui) {
        #[cfg(not(target_arch = "wasm32"))]
        crate::opencloud_ui::show(ui);
    }
}

fn divider(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, theme::divider());
}
