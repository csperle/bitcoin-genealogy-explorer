use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Vec2,
    WidgetInfo, pos2, vec2,
};

use bitcoin_genealogy_explorer::{Ancestry, Inspection, Node};

use super::{graph_layout::GraphLayout, output_details, theme};

const NODE_SIZE: Vec2 = vec2(166.0, 52.0);
const LAYER_LABEL_WIDTH: f32 = 60.0;

#[derive(Default)]
pub(super) struct GraphView {
    layout: GraphLayout,
    selected: Option<usize>,
    camera: Camera,
    drag_anchor: Option<Pos2>,
    details_open: bool,
}

impl GraphView {
    pub(super) fn update_layout(&mut self, graph: &Ancestry) {
        self.layout = GraphLayout::new(graph);
    }

    pub(super) fn selected<'a>(&self, graph: &'a Ancestry) -> Option<&'a Node> {
        self.selected.map(|index| &graph.nodes()[index])
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        graph: &Ancestry,
        label: &impl Fn(&Node) -> &'static str,
        compact: bool,
    ) {
        let previous_zoom = self.camera.zoom;
        let mut zoom_factor = 1.0;
        let mut fit = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Abstammungsgraph").strong());
            if !compact {
                let count = graph.nodes().len();
                ui.weak(if count == 1 {
                    "1 Output".to_owned()
                } else {
                    format!("{count} Outputs")
                });
            }
            if canvas_button(ui, "−", "Verkleinern").clicked() {
                zoom_factor = 1.0 / 1.25;
            }
            if canvas_button(ui, "+", "Vergrössern").clicked() {
                zoom_factor = 1.25;
            }
            fit = ui
                .button("Einpassen")
                .on_hover_text("Gesamten Graphen einpassen")
                .clicked();
            if previous_zoom < 0.01 {
                ui.weak("< 1 %");
            } else {
                ui.weak(format!("{:.0} %", previous_zoom * 100.0));
            }
            if compact
                && ui
                    .add_enabled(self.selected.is_some(), egui::Button::new("Details"))
                    .clicked()
            {
                self.details_open = true;
            }
        });
        let hint = !compact;
        let hint_height = if hint {
            ui.text_style_height(&egui::TextStyle::Small) + ui.spacing().item_spacing.y
        } else {
            0.0
        };
        let canvas_size = vec2(
            ui.available_width(),
            (ui.available_height() - hint_height).max(48.0),
        );
        let (response, painter) = ui.allocate_painter(canvas_size, Sense::drag());
        let canvas = response.rect;
        let plot = canvas_plot(canvas);
        let fit_camera = self.fit_camera(canvas);
        if fit {
            self.camera = fit_camera;
        }
        let min_zoom = fit_camera.zoom.min(0.4);
        if zoom_factor != 1.0 {
            self.camera
                .zoom_at(plot.center(), canvas, zoom_factor, min_zoom);
        }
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
                if factor != 1.0 {
                    self.camera.zoom_at(cursor, canvas, factor, min_zoom);
                }
            }
        }

        if self.camera.zoom != previous_zoom {
            ui.ctx().request_repaint();
        }
        self.paint_graph(ui, &painter, canvas, graph, label);
        if hint {
            ui.label(egui::RichText::new("Ziehen zum Verschieben  ·  Mausrad zum Zoomen  ·  Output anklicken für Details").small().color(theme::MUTED));
        }
        if compact && self.details_open {
            let style = ui.style().clone();
            let modal = egui::Modal::new(ui.scope_id().with("output_details"))
                .frame(theme::panel(theme::SURFACE))
                .show(ui.ctx(), |ui| {
                    ui.set_style(style);
                    ui.set_width(350.0);
                    ui.set_max_height((ui.ctx().content_rect().height() - 70.0).max(180.0));
                    let closed = ui.button("Schliessen").clicked();
                    output_details::show(ui, self.selected(graph).map(|node| (node, label(node))));
                    closed
                });
            self.details_open = !(modal.inner || modal.should_close());
        } else if !compact {
            self.details_open = false;
        }
    }

    fn fit_camera(&self, canvas: Rect) -> Camera {
        let plot = canvas_plot(canvas);
        let first = GraphLayout::row_y(0) - NODE_SIZE.y / 2.0;
        let last = GraphLayout::row_y(self.layout.row_count.saturating_sub(1)) + NODE_SIZE.y / 2.0;
        let zoom = ((plot.width() - 32.0).max(1.0) / (self.layout.width + NODE_SIZE.x))
            .min((plot.height() - 32.0).max(1.0) / (last - first))
            .min(1.0);
        Camera {
            pan: vec2(0.0, 16.0 - first * zoom),
            zoom,
        }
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
        painter.rect_filled(canvas, 8.0, theme::CANVAS);
        painter.rect_stroke(
            canvas,
            8.0,
            Stroke::new(1.0, theme::BORDER),
            StrokeKind::Inside,
        );
        let plot = canvas_plot(canvas);
        let graph_painter = painter.with_clip_rect(plot);
        let rail = Rect::from_min_max(
            canvas.min + vec2(1.0, 1.0),
            pos2(plot.left(), canvas.bottom() - 1.0),
        );
        painter.rect_filled(
            rail,
            egui::CornerRadius {
                nw: 7,
                sw: 7,
                ..Default::default()
            },
            theme::SURFACE,
        );
        painter.vline(
            plot.left(),
            canvas.y_range(),
            Stroke::new(1.0, theme::BORDER),
        );
        for x in (12..plot.width() as i32).step_by(20) {
            for y in (12..plot.height() as i32).step_by(20) {
                graph_painter.circle_filled(
                    plot.min + vec2(x as f32, y as f32),
                    0.9,
                    theme::BORDER,
                );
            }
        }

        let row_height = (GraphLayout::row_y(1) - GraphLayout::row_y(0)) * self.camera.zoom;
        let label_stride = (36.0 / row_height).ceil() as usize;
        for layer in (0..self.layout.row_count).step_by(label_stride.max(1)) {
            let row = GraphLayout::row_y(layer);
            let y = self.camera.screen_position(vec2(0.0, row), canvas).y;
            if y < canvas.top() + 10.0 || y > canvas.bottom() - 10.0 {
                continue;
            }
            painter.text(
                pos2(rail.center().x, y),
                Align2::CENTER_CENTER,
                format!("Layer {layer}"),
                FontId::proportional(11.0),
                theme::MUTED,
            );
            graph_painter.hline(
                plot.x_range(),
                y,
                Stroke::new(1.0, Color32::from_rgb(31, 44, 53)),
            );
        }

        for (source, destination) in graph.edges() {
            let from = self.node_rect(source, canvas);
            let to = self.node_rect(destination, canvas);
            if !from.union(to).intersects(plot) {
                continue;
            }
            let highlighted = self.selected == Some(source) || self.selected == Some(destination);
            let color = if highlighted {
                theme::ACCENT
            } else {
                Color32::from_rgb(100, 123, 139)
            };
            let direction = (to.center() - from.center()).normalized();
            let offset = (from.size() / direction.abs()).min_elem() / 2.0;
            let start = from.center() + direction * offset;
            let end = to.center() - direction * offset;
            let head = end - direction * (8.0 * self.camera.zoom);
            let wing = direction.rot90() * (4.0 * self.camera.zoom);
            graph_painter.line_segment(
                [start, head],
                Stroke::new(if highlighted { 2.0 } else { 1.25 }, color),
            );
            graph_painter.add(egui::Shape::convex_polygon(
                vec![end, head + wing, head - wing],
                color,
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
                ui.ctx().request_repaint();
            }
            if hit.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let selected = self.selected == Some(index);
            let label = label(node);
            hit.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, label));
            let caption = node_caption(node);
            if self.camera.zoom < 0.65 {
                hit.clone().on_hover_text(format!("{label} · {caption}"));
            }

            let (fill, accent) = if node.output.coinbase {
                (Color32::from_rgb(58, 44, 29), theme::AMBER)
            } else if node.is_root {
                (Color32::from_rgb(23, 53, 51), theme::ACCENT)
            } else {
                (Color32::from_rgb(31, 45, 56), theme::MUTED)
            };
            let border = if selected || hit.has_focus() {
                Stroke::new(2.0, theme::ACCENT)
            } else if hit.hovered() {
                Stroke::new(1.0, theme::TEXT)
            } else {
                Stroke::new(1.0, theme::BORDER)
            };
            graph_painter.rect(
                rect,
                7.0 * self.camera.zoom,
                fill,
                border,
                StrokeKind::Inside,
            );
            let scale = self.camera.zoom;
            let open =
                !node.inspection.is_complete() && !matches!(node.inspection, Inspection::Pending);
            graph_painter.circle_filled(
                rect.left_center() + vec2(12.0 * scale, 0.0),
                3.0 * scale,
                if open { theme::AMBER } else { accent },
            );
            if scale >= 0.65 {
                let text_start = rect.left_center() + vec2(22.0 * scale, 0.0);
                let text_painter = graph_painter.with_clip_rect(rect.shrink(4.0 * scale));
                text_painter.text(
                    text_start - vec2(0.0, 8.0 * scale),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(14.0 * scale),
                    theme::TEXT,
                );
                text_painter.text(
                    text_start + vec2(0.0, 10.0 * scale),
                    Align2::LEFT_CENTER,
                    caption,
                    FontId::monospace(11.0 * scale),
                    if open { theme::AMBER } else { accent },
                );
            }
        }
    }
}

fn canvas_plot(canvas: Rect) -> Rect {
    Rect::from_min_max(canvas.left_top() + vec2(LAYER_LABEL_WIDTH, 0.0), canvas.max)
}

fn canvas_button(ui: &mut egui::Ui, symbol: &str, label: &str) -> egui::Response {
    let button = ui.add_sized(
        [30.0, ui.spacing().interact_size.y],
        egui::Button::new(symbol),
    );
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    button.on_hover_text(label)
}

fn node_caption(node: &Node) -> String {
    let status = match &node.inspection {
        Inspection::Pending => "offen",
        Inspection::Coinbase => "Endpunkt",
        Inspection::Unavailable | Inspection::Inconsistent => "Daten fehlen",
        Inspection::Inputs(_) if node.inspection.is_complete() => "geprüft",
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

    fn zoom_at(&mut self, cursor: Pos2, canvas: Rect, factor: f32, min_zoom: f32) {
        let zoom = (self.zoom * factor).clamp(min_zoom.min(self.zoom), 2.5);
        if zoom != self.zoom {
            let offset = cursor - self.screen_position(Vec2::ZERO, canvas);
            self.pan += offset * (1.0 - zoom / self.zoom);
            self.zoom = zoom;
        }
    }
}
