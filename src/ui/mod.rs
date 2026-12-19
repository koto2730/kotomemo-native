pub mod api_preset_dialog;
pub mod cursor_position;
pub mod editor_font;
pub mod editor_pane;
pub mod find_replace_bar;
pub mod images_view;
pub mod ime;
pub mod save_first_dialog;
pub mod send_palette;
pub mod status_bar;
pub mod suggested_filename;
pub mod syntax_colors;
pub mod tab_bar;

/// An id for a top-level container (panel or dialog window) that is unique
/// per OS window.
///
/// egui keeps per-id container state (a panel's last size, a dialog's size,
/// scroll offsets inside it) in `ctx.data`, which every viewport of the app
/// shares. A fixed id like `"toolbar"` therefore makes two kotomemo windows
/// overwrite each other's state every frame — the cause of the Find bar
/// rendering as an empty, unclickable band after a tab was dragged into its
/// own window. Salting the id with the viewport keeps each window separate.
pub fn per_window_id(ctx: &egui::Context, name: &str) -> egui::Id {
    egui::Id::new((name, ctx.viewport_id()))
}

#[cfg(test)]
mod tests {
    use super::per_window_id;
    use egui::{RawInput, ViewportId};

    /// Runs one frame of `viewport` with a top panel holding `rows` labels
    /// and returns how tall the panel's clip rect is — i.e. how much of its
    /// content is actually visible and clickable.
    fn panel_clip_height(
        ctx: &egui::Context,
        viewport: ViewportId,
        rows: usize,
        per_window: bool,
    ) -> f32 {
        let mut input = RawInput {
            viewport_id: viewport,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };
        input.viewports.insert(viewport, Default::default());
        let mut clip = 0.0;
        let out = ctx.run_ui(input, |ui| {
            let id = if per_window {
                per_window_id(ui.ctx(), "toolbar")
            } else {
                egui::Id::new("toolbar")
            };
            egui::Panel::top(id).show(ui, |ui| {
                for i in 0..rows {
                    ui.label(format!("row {i}"));
                }
                clip = ui.clip_rect().height();
            });
        });
        out.drop_without_applying_deltas();
        clip
    }

    /// Alternates frames of two windows, as eframe does, where only window A
    /// shows the taller toolbar (Find bar open). Returns A's clip height
    /// after the state has had a few frames to settle.
    fn settled_clip_of_tall_window(per_window: bool) -> f32 {
        let ctx = egui::Context::default();
        let a = ViewportId::ROOT;
        let b = ViewportId::from_hash_of("second_window");
        let mut clip = 0.0;
        for _ in 0..4 {
            clip = panel_clip_height(&ctx, a, 4, per_window);
            panel_clip_height(&ctx, b, 1, per_window);
        }
        clip
    }

    #[test]
    fn a_shared_panel_id_clips_the_taller_window() {
        // Documents the egui behaviour behind the bug: with one id for both
        // windows, A is clipped to B's shorter panel.
        let shared = settled_clip_of_tall_window(false);
        let separate = settled_clip_of_tall_window(true);
        assert!(shared < separate, "shared {shared} vs separate {separate}");
    }

    #[test]
    fn per_window_ids_keep_the_taller_panel_fully_visible() {
        let ctx = egui::Context::default();
        let alone = {
            let mut clip = 0.0;
            for _ in 0..4 {
                clip = panel_clip_height(&ctx, ViewportId::ROOT, 4, true);
            }
            clip
        };
        assert_eq!(settled_clip_of_tall_window(true), alone);
    }
}
