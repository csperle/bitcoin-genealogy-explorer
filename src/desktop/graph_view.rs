use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Vec2,
    WidgetInfo, pos2, vec2,
};

use bitcoin_genealogy_explorer::{Ancestry, Inspection, Node};

use super::graph_layout::GraphLayout;

const NODE_SIZE: Vec2 = vec2(178.0, 54.0);
const LAYER_LABEL_WIDTH: f32 = 64.0;

#[derive(Default)]
pub(super) struct GraphView {
    layout: GraphLayout,
    selected: Option<usize>,
    camera: Camera,
    drag_anchor: Option<Pos2>,
}

impl GraphView {
    pub(super) fn update_layout(&mut self, graph: &Ancestry) {
        self.layout = GraphLayout::new(graph);
    }

    pub(super) fn show<'a>(
        &mut self,
        ui: &mut egui::Ui,
        graph: &'a Ancestry,
        canvas_size: Vec2,
        label: &impl Fn(&Node) -> &'static str,
    ) -> Option<&'a Node> {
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

        self.paint_graph(ui, &painter, canvas, graph, label);
        self.selected.map(|index| &graph.nodes()[index])
    }

    fn node_rect(&self, index: usize, canvas: Rect) -> Rect {
        let center = self
            .camera
            .screen_position(self.layout.positions[index], canvas);
        Rect::from_center_size(center, NODE_SIZE * self.camera.zoom)
    }

    fn paint_graph(
        &mut self,
        ui: &mut egui::Ui,
        painter: &Painter,
        canvas: Rect,
        graph: &Ancestry,
        label: &impl Fn(&Node) -> &'static str,
    ) {
        let background = Color32::from_rgb(19, 25, 35);
        let muted = Color32::from_rgb(163, 178, 198);
        painter.rect_filled(canvas, 8.0, background);

        for layer in 0..self.layout.row_count {
            let row = GraphLayout::row_y(layer);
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

        let plot = Rect::from_min_max(canvas.left_top() + vec2(LAYER_LABEL_WIDTH, 0.0), canvas.max);
        let painter = painter.with_clip_rect(plot);
        for (from, to) in graph.edges() {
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

        for (index, node) in graph.nodes().iter().enumerate() {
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
            let label = label(node);
            hit.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, label));

            let (fill, accent) = if node.output.coinbase {
                (
                    Color32::from_rgb(61, 46, 24),
                    Color32::from_rgb(245, 194, 112),
                )
            } else if node.is_root {
                (
                    Color32::from_rgb(29, 50, 76),
                    Color32::from_rgb(125, 189, 252),
                )
            } else {
                (Color32::from_rgb(35, 44, 61), muted)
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
                label,
                FontId::proportional(15.0 * scale),
                Color32::WHITE,
            );
            painter.text(
                rect.center() + vec2(0.0, 10.0 * scale),
                Align2::CENTER_CENTER,
                node_caption(node),
                FontId::monospace(12.0 * scale),
                accent,
            );
        }
    }
}

fn node_caption(node: &Node) -> String {
    let status = match &node.inspection {
        Inspection::Pending => "offen",
        Inspection::Coinbase => "Endpunkt",
        Inspection::Unavailable | Inspection::Inconsistent => "Daten fehlen",
        Inspection::Inputs(_) if node.inspection.is_complete() => "untersucht",
        Inspection::Inputs(_) => "Inputs offen",
    };
    format!("Output #{} · {status}", node.output.id.index)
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
        canvas.center_top() + vec2(LAYER_LABEL_WIDTH / 2.0, 0.0) + self.pan + position * self.zoom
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
