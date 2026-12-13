use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Vec2,
    WidgetInfo, pos2, vec2,
};

use crate::graph::{Graph, NodeKind};

const NEXT_LAYER: &str = "Nächsten Layer anzeigen";
const NODE_SIZE: Vec2 = vec2(178.0, 54.0);
const FIRST_ROW: f32 = 82.0;
const ROW_SPACING: f32 = 132.0;
const COLUMN_SPACING: f32 = 228.0;

pub(crate) struct GraphView {
    positions: Vec<Vec2>,
    visible_layer: usize,
    selected: Option<usize>,
    camera: Camera,
    drag_anchor: Option<Pos2>,
}

impl GraphView {
    pub(crate) fn new(graph: &Graph) -> Self {
        let mut row_lengths = vec![0; graph.last_layer() + 1];
        for node in graph.nodes {
            row_lengths[node.layer] += 1;
        }
        let mut next_column = vec![0; row_lengths.len()];
        let positions = graph
            .nodes
            .iter()
            .map(|node| {
                let column = &mut next_column[node.layer];
                let center = (row_lengths[node.layer] - 1) as f32 / 2.0;
                let x = (*column as f32 - center) * COLUMN_SPACING;
                *column += 1;
                vec2(x, FIRST_ROW + node.layer as f32 * ROW_SPACING)
            })
            .collect();
        Self {
            positions,
            visible_layer: 0,
            selected: None,
            camera: Camera::default(),
            drag_anchor: None,
        }
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui, graph: &Graph) {
        ui.horizontal_wrapped(|ui| {
            let has_next = self.visible_layer < graph.last_layer();
            if ui
                .add_enabled(has_next, egui::Button::new(NEXT_LAYER))
                .clicked()
            {
                self.visible_layer += 1;
            }
            ui.label("Mausrad zoomt · Hintergrund ziehen verschiebt");
        });
        ui.add_space(6.0);

        let canvas_size = vec2(
            ui.available_width(),
            (ui.available_height() - 108.0).max(0.0),
        );
        let (response, painter) = ui.allocate_painter(canvas_size, Sense::drag());
        let canvas = response.rect;
        if response.drag_started() {
            self.drag_anchor = ui
                .input(|input| input.pointer.press_origin())
                .map(|origin| origin - self.camera.pan);
        }
        if (response.dragged() || response.drag_stopped())
            && let (Some(anchor), Some(pointer)) =
                (self.drag_anchor, response.interact_pointer_pos())
        {
            self.camera.pan = pointer - anchor;
        }
        if response.drag_stopped() {
            self.drag_anchor = None;
        }
        if response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else {
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            if let Some(cursor) = ui.input(|input| input.pointer.hover_pos())
                && ui.rect_contains_pointer(canvas)
            {
                let factor = ui.input(|input| {
                    input.zoom_delta() * (input.smooth_scroll_delta.y * 0.004).exp()
                });
                self.camera.zoom_at(cursor, canvas, factor);
            }
        }

        self.paint_graph(ui, &painter, canvas, graph);
        ui.add_space(8.0);
        ui.heading("Output-Details");
        if let Some(index) = self.selected {
            let node = &graph.nodes[index];
            ui.label(format!(
                "{} · Output-Index {} · Layer {}",
                node.label, node.output_index, node.layer
            ));
            ui.horizontal_wrapped(|ui| {
                ui.label("Transaktions-ID");
                ui.monospace(node.txid);
            });
        } else {
            ui.label("Wähle einen Output im Graphen aus.");
        }
    }

    fn node_rect(&self, index: usize, canvas: Rect) -> Rect {
        let center = self.camera.screen_position(self.positions[index], canvas);
        Rect::from_center_size(center, NODE_SIZE * self.camera.zoom)
    }

    fn paint_graph(&mut self, ui: &mut egui::Ui, painter: &Painter, canvas: Rect, graph: &Graph) {
        let background = Color32::from_rgb(19, 25, 35);
        let muted = Color32::from_rgb(163, 178, 198);
        painter.rect_filled(canvas, 8.0, background);

        for layer in 0..=self.visible_layer {
            let row = FIRST_ROW + layer as f32 * ROW_SPACING;
            let y = self.camera.screen_position(vec2(0.0, row), canvas).y;
            let x = canvas.left() + 14.0;
            painter.text(
                pos2(x, y - 10.0),
                Align2::LEFT_CENTER,
                format!("Layer {layer}"),
                FontId::proportional(13.0),
                muted,
            );
            painter.line_segment(
                [pos2(x, y + 5.0), pos2(canvas.right() - 14.0, y + 5.0)],
                Stroke::new(1.0, Color32::from_rgb(36, 47, 63)),
            );
        }

        let plot = Rect::from_min_max(canvas.left_top() + vec2(64.0, 0.0), canvas.max);
        let painter = painter.with_clip_rect(plot);
        for (from, to) in graph.visible_edges(self.visible_layer) {
            let from = self.node_rect(from, canvas);
            let to = self.node_rect(to, canvas);
            let direction = (to.center() - from.center()).normalized();
            let offset = (from.size() / direction.abs()).min_elem() / 2.0;
            let start = from.center() + direction * offset;
            let end = to.center() - direction * offset;
            let head = end - direction * (9.0 * self.camera.zoom);
            let wing = direction.rot90() * (4.0 * self.camera.zoom);
            painter.line_segment([start, head], Stroke::new(1.5, muted));
            painter.add(egui::Shape::convex_polygon(
                vec![end, head + wing, head - wing],
                muted,
                Stroke::NONE,
            ));
        }

        for (index, node) in graph.visible_nodes(self.visible_layer) {
            let rect = self.node_rect(index, canvas);
            if !rect.intersects(plot) {
                continue;
            }
            let hit = ui.interact(
                rect.intersect(plot),
                ui.scope_id().with(("output", index)),
                Sense::click(),
            );
            if hit.clicked() {
                self.selected = Some(index);
            }
            if hit.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let selected = self.selected == Some(index);
            hit.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, node.label));

            let (fill, accent) = match node.kind {
                NodeKind::Root => (
                    Color32::from_rgb(29, 50, 76),
                    Color32::from_rgb(125, 189, 252),
                ),
                NodeKind::Ancestor => (Color32::from_rgb(35, 44, 61), muted),
                NodeKind::Coinbase => (
                    Color32::from_rgb(61, 46, 24),
                    Color32::from_rgb(245, 194, 112),
                ),
            };
            let border = if selected || hit.has_focus() {
                Stroke::new(2.0, Color32::WHITE)
            } else {
                Stroke::new(1.0, accent)
            };
            painter.rect(rect, 7.0, fill, border, StrokeKind::Inside);
            let scale = self.camera.zoom;
            painter.text(
                rect.center() - vec2(0.0, 8.0 * scale),
                Align2::CENTER_CENTER,
                node.label,
                FontId::proportional(15.0 * scale),
                Color32::WHITE,
            );
            painter.text(
                rect.center() + vec2(0.0, 10.0 * scale),
                Align2::CENTER_CENTER,
                format!("Output #{}", node.output_index),
                FontId::monospace(12.0 * scale),
                accent,
            );
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Camera {
    pan: Vec2,
    zoom: f32,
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
    fn screen_position(self, position: Vec2, canvas: Rect) -> Pos2 {
        canvas.center_top() + self.pan + position * self.zoom
    }

    fn zoom_at(&mut self, cursor: Pos2, canvas: Rect, factor: f32) {
        let zoom = (self.zoom * factor).clamp(0.4, 2.5);
        if zoom != self.zoom {
            let offset = cursor - self.screen_position(Vec2::ZERO, canvas);
            self.pan += offset * (1.0 - zoom / self.zoom);
            self.zoom = zoom;
        }
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;
    use crate::ExplorerApp;

    fn harness() -> Harness<'static, ExplorerApp> {
        Harness::builder()
            .with_size(vec2(850.0, 620.0))
            .build_eframe(|_| ExplorerApp::new())
    }

    #[test]
    fn revealing_layers_preserves_selection_and_visible_layout() {
        let mut app = harness();
        app.get_by_role_and_label(Role::Label, crate::APP_TITLE);
        let root = app.get_by_label("Ausgang A").rect();
        app.get_by_label("Ausgang B");
        assert!(app.query_by_label("Gemeinsamer Vorfahr").is_none());
        assert!(app.query_by_label("Coinbase").is_none());
        assert_eq!(app.state().graph.visible_edges(0).count(), 0);

        app.get_by_label("Ausgang A").click();
        app.run();
        app.get_by_label("Ausgang A · Output-Index 0 · Layer 0");
        app.get_by_label(app.state().graph.nodes[0].txid);

        app.get_by_label(NEXT_LAYER).click();
        app.run();
        let shared = app.get_by_label("Gemeinsamer Vorfahr").rect();
        app.get_by_label("Weiterer Vorfahr");
        assert!(app.query_by_label("Coinbase").is_none());
        let state = app.state();
        assert_eq!(state.view.visible_layer, 1);
        assert_eq!(
            state.graph.visible_edges(1).collect::<Vec<_>>(),
            [(0, 2), (1, 2), (1, 3)]
        );
        assert_eq!(app.get_by_label("Ausgang A").rect(), root);

        app.get_by_label(NEXT_LAYER).click();
        app.run();
        app.get_by_label("Coinbase");
        assert_eq!(app.get_by_label("Gemeinsamer Vorfahr").rect(), shared);
        assert_eq!(app.get_by_label("Ausgang A").rect(), root);
        app.get_by_label("Ausgang A · Output-Index 0 · Layer 0");
        let state = app.state();
        assert_eq!(state.view.visible_layer, 2);
        assert_eq!(state.view.selected, Some(0));
        assert_eq!(
            state.graph.visible_edges(2).collect::<Vec<_>>(),
            [(0, 2), (1, 2), (1, 3), (2, 4), (3, 4)]
        );
    }

    #[test]
    fn canvas_preserves_pan_and_cursor_centered_zoom_when_extending() {
        let mut app = harness();
        let root = app.get_by_label("Ausgang A").rect();
        let start = root.center() + vec2(0.0, 42.0);
        let shift = vec2(28.0, 22.0);
        app.hover_at(start - vec2(85.0, 12.0));
        app.run();
        app.hover_at(start);
        app.drag_at(start);
        app.run();
        assert_eq!(app.get_by_label("Ausgang A").rect(), root);
        app.hover_at(start + shift);
        app.run();
        app.drop_at(start + shift);
        app.run();
        assert_eq!(app.get_by_label("Ausgang A").rect(), root.translate(shift));

        let center = root.center() + shift;
        app.hover_at(center);
        app.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: vec2(0.0, 1.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        });
        app.run();
        let zoomed = app.get_by_label("Ausgang A").rect();
        assert!(zoomed.width() > root.width());
        assert!(zoomed.center().distance(center) < 0.01);
        let camera = app.state().view.camera;

        app.get_by_label(NEXT_LAYER).click();
        app.run();
        assert_eq!(app.state().view.camera, camera);
        assert_eq!(app.get_by_label("Ausgang A").rect(), zoomed);
    }
}
