use super::{LAYER_LABEL_WIDTH, VIEWPORT_BUTTON_GAP, canvas_plot};
use eframe::egui::{Pos2, Rect, Vec2, vec2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Camera {
    pub(super) pan: Vec2,
    pub(super) zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            pan: Vec2::ZERO,
            zoom: 1.0,
        }
    }
}

impl Camera {
    pub(super) fn fit(canvas: Rect, overlays: [Rect; 2], bounds: Rect) -> Camera {
        const MARGIN: f32 = 16.0;
        let plot = canvas_plot(canvas);
        let mut zoom = ((plot.width() - 2.0 * MARGIN).max(1.0) / bounds.width())
            .min((plot.height() - 2.0 * MARGIN).max(1.0) / bounds.height())
            .min(1.0);
        for overlay in overlays {
            let beside_overlay = (overlay.left() - plot.center().x)
                .max(plot.center().x - overlay.right())
                - VIEWPORT_BUTTON_GAP;
            let above_overlay = overlay.top() - plot.top() - MARGIN - VIEWPORT_BUTTON_GAP;
            let unobstructed_zoom =
                (2.0 * beside_overlay / bounds.width()).max(above_overlay / bounds.height());
            if unobstructed_zoom > 0.0 {
                zoom = zoom.min(unobstructed_zoom);
            }
        }
        Camera {
            pan: vec2(0.0, MARGIN - bounds.top() * zoom),
            zoom,
        }
    }

    pub(super) fn screen_position(self, position: Vec2, canvas: Rect) -> Pos2 {
        canvas.center_top() + vec2(LAYER_LABEL_WIDTH / 2.0, 0.0) + self.pan + position * self.zoom
    }

    pub(super) fn graph_position(self, position: Pos2, canvas: Rect) -> Pos2 {
        ((position - self.screen_position(Vec2::ZERO, canvas)) / self.zoom).to_pos2()
    }

    pub(super) fn zoom_at(&mut self, cursor: Pos2, canvas: Rect, factor: f32, min_zoom: f32) {
        let zoom = (self.zoom * factor).clamp(min_zoom.min(self.zoom), 2.5);
        if zoom != self.zoom {
            let offset = cursor - self.screen_position(Vec2::ZERO, canvas);
            self.pan += offset * (1.0 - zoom / self.zoom);
            self.zoom = zoom;
        }
    }
}
