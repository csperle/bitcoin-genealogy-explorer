use eframe::egui::{
    self, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Vec2, WidgetInfo, pos2, vec2,
};

use super::{
    graph_layer_filter::GraphLayerFilter,
    graph_layout::{COLUMN_SPACING, GraphLayout},
    theme,
};

const SIZE: Vec2 = vec2(112.0, 72.0);
const GAP: f32 = 6.0;
const LABEL: &str = "Graphübersicht";

pub(super) struct GraphMinimap {
    pub(super) panel: Rect,
    projection: MinimapProjection,
}

impl GraphMinimap {
    pub(super) fn new(plot: Rect, controls: Rect, bounds: Rect) -> Option<Self> {
        let upper_corner = controls.right_top() - vec2(0.0, GAP);
        let upper_size = SIZE.min(upper_corner - plot.min - Vec2::splat(GAP));
        let side_corner = controls.left_bottom() - vec2(GAP, 0.0);
        let side_size = SIZE.min(side_corner - plot.min - Vec2::splat(GAP));
        let panel = if upper_size.min_elem() >= 4.0 * GAP {
            Rect::from_min_max(upper_corner - upper_size, upper_corner)
        } else if side_size.min_elem() >= 4.0 * GAP {
            Rect::from_min_max(side_corner - side_size, side_corner)
        } else {
            return None;
        };
        Some(Self {
            panel,
            projection: MinimapProjection::new(panel.shrink(GAP), bounds),
        })
    }

    pub(super) fn show(
        &self,
        ui: &mut egui::Ui,
        layout: &GraphLayout,
        layer_filter: &GraphLayerFilter,
        node_size: Vec2,
        visible: Rect,
    ) -> Option<Pos2> {
        let response = ui.interact(
            self.panel,
            ui.scope_id().with("graph_minimap"),
            Sense::click(),
        );
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, LABEL));
        let painter = ui.painter();
        let border = if response.has_focus() {
            theme::ACCENT
        } else if response.hovered() {
            theme::MUTED
        } else {
            theme::BORDER
        };
        painter.rect(
            self.panel,
            8.0,
            theme::SURFACE,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );

        let map_painter = painter.with_clip_rect(self.panel.shrink(1.0));
        let projection = self.projection;
        let node_extent = (node_size * projection.scale).max(Vec2::splat(1.0));
        let column_spacing = COLUMN_SPACING * projection.scale;
        let mut dense_rows = [0.0_f32; SIZE.y as usize];
        for (layer, &count) in layout.row_lengths.iter().enumerate() {
            if count == 0 || !layer_filter.is_visible(layer) {
                continue;
            }
            let center = projection.to_map(pos2(0.0, GraphLayout::row_y(layer)));
            let spread = (count - 1) as f32 * column_spacing;
            if column_spacing < 2.0 {
                // Very close rows share one overview mark at this resolution.
                let pixel = (center.y - self.panel.top()) as usize;
                dense_rows[pixel] = dense_rows[pixel].max(node_extent.x + spread);
            } else {
                for column in 0..count {
                    let offset = column as f32 * column_spacing - spread / 2.0;
                    map_painter.rect_filled(
                        Rect::from_center_size(center + vec2(offset, 0.0), node_extent),
                        0.0,
                        theme::GRAPH_EDGE,
                    );
                }
            }
        }
        for (pixel, width) in dense_rows
            .into_iter()
            .enumerate()
            .filter(|(_, width)| *width > 0.0)
        {
            map_painter.rect_filled(
                Rect::from_center_size(
                    pos2(
                        projection.map.center().x,
                        self.panel.top() + pixel as f32 + 0.5,
                    ),
                    vec2(width, 1.0),
                ),
                0.0,
                theme::GRAPH_EDGE,
            );
        }
        let viewport = Rect::from_min_max(
            projection.to_map(visible.min),
            projection.to_map(visible.max),
        )
        .intersect(projection.map);
        if viewport.is_positive() {
            map_painter.rect_stroke(
                viewport,
                0.0,
                Stroke::new(1.5, theme::ACCENT),
                StrokeKind::Outside,
            );
        }

        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let target = response.clicked().then(|| {
            let point = response
                .interact_pointer_pos()
                .unwrap_or(self.panel.center());
            projection.to_graph(projection.map.clamp(point))
        });
        response.on_hover_text("Graphübersicht · Zum Zentrieren klicken");
        target
    }
}

#[derive(Clone, Copy)]
struct MinimapProjection {
    graph: Rect,
    map: Rect,
    scale: f32,
}

impl MinimapProjection {
    fn new(area: Rect, graph: Rect) -> Self {
        let scale = (area.size() / graph.size()).min_elem();
        Self {
            graph,
            map: Rect::from_center_size(area.center(), graph.size() * scale),
            scale,
        }
    }

    fn to_map(self, position: Pos2) -> Pos2 {
        self.map.center() + (position - self.graph.center()) * self.scale
    }

    fn to_graph(self, position: Pos2) -> Pos2 {
        self.graph.center() + (position - self.map.center()) / self.scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_preserves_aspect_ratio_and_round_trips() {
        let graph = Rect::from_min_max(pos2(-600.0, 23.0), pos2(600.0, 323.0));
        let area = Rect::from_min_size(pos2(100.0, 50.0), vec2(100.0, 60.0));
        let projection = MinimapProjection::new(area, graph);
        assert_eq!(projection.map.center(), area.center());
        assert_eq!(projection.map.size(), vec2(100.0, 25.0));
        assert_eq!(projection.to_map(graph.min), projection.map.min);
        assert_eq!(projection.to_map(graph.max), projection.map.max);
        let target = pos2(-360.0, 282.0);
        assert!(
            projection
                .to_graph(projection.to_map(target))
                .distance(target)
                < 0.001
        );
    }
}
