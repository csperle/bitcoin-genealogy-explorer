use eframe::egui::{
    self, Align2, FontId, Painter, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Vec2, WidgetInfo,
    pos2, vec2,
};

use bitcoin_genealogy_explorer::{Analysis, Ancestry, PathStatistics};

use super::{
    DisplayOptions, analysis_statistics, browser::Link, display_time::DisplayTimeZone,
    graph_layer_filter::GraphLayerFilter, graph_layout::GraphLayout, graph_minimap::GraphMinimap,
    graph_search::GraphSearch, output_details, output_format, theme,
};

const NODE_SIZE: Vec2 = vec2(174.0, 82.0);
const GROUP_TOP: f32 = 21.0;
const GROUP_PADDING: f32 = 6.0;
const NODE_TRACE_SIZE: f32 = 18.0;
const NODE_TRACE_GAP: f32 = 2.0;
const LAYER_LABEL_WIDTH: f32 = 60.0;
const VIEWPORT_BUTTON_SIZE: f32 = 30.0;
const VIEWPORT_BUTTON_GAP: f32 = 4.0;
const MINIMAP_TOGGLE: &str = "Minimap anzeigen";
const TRANSACTION_GROUP_TOGGLE: &str = "Nach Transaktion gruppieren";
const SHARED_ANCESTOR_TOGGLE: &str = "Gemeinsame Vorfahren hervorheben";

mod graph_camera;
mod graph_node_label;
mod graph_renderer;
mod pattern_symbol;
use graph_camera::Camera;

struct NodeHit {
    index: usize,
    rect: Rect,
    hit: egui::Response,
}

#[derive(Default)]
pub(super) struct GraphView {
    layout: GraphLayout,
    selected: Option<usize>,
    path_statistics: Option<PathStatistics>,
    camera: Camera,
    drag_anchor: Option<Pos2>,
    details_open: bool,
    group_transactions: bool,
    highlight_shared_ancestors: bool,
    minimap_hidden: bool,
    search: GraphSearch,
    layer_filter: GraphLayerFilter,
}

impl GraphView {
    pub(super) fn update_layout(&mut self, graph: &Ancestry) {
        self.layout = GraphLayout::new(graph);
        self.layer_filter.update_layer_count(self.layout.row_count);
        self.update_path_statistics(graph);
        self.search.refresh(graph);
    }

    fn update_path_statistics(&mut self, graph: &Ancestry) {
        self.path_statistics = self.selected.and_then(|index| graph.path_statistics(index));
    }

    fn select(&mut self, graph: &Ancestry, index: usize) {
        if self.selected != Some(index) {
            self.selected = Some(index);
            self.update_path_statistics(graph);
        }
    }

    pub(super) fn reset_analysis(&mut self) {
        *self = Self {
            group_transactions: self.group_transactions,
            minimap_hidden: self.minimap_hidden,
            ..Self::default()
        };
    }

    pub(super) fn show_details(
        &self,
        ui: &mut egui::Ui,
        analysis: &Analysis,
        dismissible: bool,
        display: DisplayOptions<'_>,
    ) -> (bool, Option<Link>) {
        let selected = self.selected.map(|index| {
            (
                &analysis.graph().nodes()[index],
                self.layout.edge_counts[index],
            )
        });
        output_details::show(
            ui,
            analysis,
            selected,
            self.path_statistics.as_ref(),
            dismissible,
            display,
        )
    }

    pub(super) fn show_toolbar(
        &mut self,
        ui: &mut egui::Ui,
        graph: &Ancestry,
        compact: bool,
        statistics_open: &mut bool,
    ) -> Option<usize> {
        let toolbar_rect = ui.available_rect_before_wrap();
        let short_title = compact || toolbar_rect.width() < 570.0;
        ui.horizontal(|ui| {
            ui.strong(if short_title {
                "Graph"
            } else {
                "Abstammungsgraph"
            });
            let has_graph = !graph.nodes().is_empty();
            if has_graph && !compact {
                ui.weak(output_format::quantity(
                    graph.nodes().len(),
                    "Output",
                    "Outputs",
                ));
            }
            if has_graph {
                if self.camera.zoom < 0.01 {
                    ui.weak("< 1 %");
                } else {
                    ui.weak(format!(
                        "{} %",
                        output_format::number((self.camera.zoom * 100.0).round() as u32)
                    ));
                }
            }
            if has_graph
                && compact
                && ui
                    .add_enabled(self.selected.is_some(), egui::Button::new("Details"))
                    .clicked()
            {
                self.details_open = true;
                *statistics_open = false;
            }
            let target = ui
                .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    analysis_statistics::toggle(ui, statistics_open);
                    if has_graph {
                        let target =
                            self.search
                                .show(ui, graph, self.selected, toolbar_rect.left());
                        if let Some(index) = target {
                            self.layer_filter.reveal(graph.nodes()[index].layer);
                        }
                        self.layer_filter.show(ui, self.layout.row_count);
                        self.show_shared_ancestor_toggle(ui);
                        target
                    } else {
                        None
                    }
                })
                .inner;
            if target.is_some() && compact {
                *statistics_open = false;
            }
            target
        })
        .inner
    }

    fn show_shared_ancestor_toggle(&mut self, ui: &mut egui::Ui) {
        let size = ui.spacing().interact_size.y;
        let button = ui.add(
            theme::toolbar_toggle("", self.highlight_shared_ancestors).min_size(vec2(size, size)),
        );
        if button.clicked() {
            self.highlight_shared_ancestors = !self.highlight_shared_ancestors;
        }
        button.widget_info(|| {
            WidgetInfo::selected(
                Role::Button,
                true,
                self.highlight_shared_ancestors,
                SHARED_ANCESTOR_TOGGLE,
            )
        });

        let center = button.rect.center();
        let color = if self.highlight_shared_ancestors {
            theme::SHARED_ANCESTOR
        } else {
            ui.style().interact(&button).fg_stroke.color
        };
        ui.painter().add(egui::Shape::line(
            vec![center + vec2(-6.0, -5.0), center, center + vec2(6.0, -5.0)],
            Stroke::new(1.5, color),
        ));
        graph_renderer::paint_ancestor_marker(ui.painter(), center + vec2(0.0, 3.0), 3.5, color);
        button.on_hover_text(SHARED_ANCESTOR_TOGGLE);
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        analysis: &Analysis,
        compact: bool,
        target: Option<usize>,
        display: DisplayOptions<'_>,
    ) -> (Option<usize>, Option<Link>) {
        let graph = analysis.graph();
        let previous_camera = self.camera;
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
        let controls = viewport_controls_rect(canvas);
        let group_control = transaction_group_control_rect(plot);
        let bounds = self.graph_bounds();
        let minimap = if self.minimap_hidden {
            None
        } else {
            GraphMinimap::new(plot, controls, bounds)
        };
        let right_overlay = minimap
            .as_ref()
            .map_or(controls, |minimap| controls.union(minimap.panel));
        let fit_camera = Camera::fit(canvas, [group_control, right_overlay], bounds);
        let min_zoom = fit_camera.zoom.min(0.4);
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
                && !controls.contains(cursor)
                && !group_control.contains(cursor)
                && !minimap
                    .as_ref()
                    .is_some_and(|map| map.panel.contains(cursor))
            {
                let factor = ui.input(|input| {
                    input.zoom_delta() * (input.smooth_scroll_delta.y * 0.004).exp()
                });
                if factor != 1.0 {
                    self.camera.zoom_at(cursor, canvas, factor, min_zoom);
                }
            }
        }

        if let Some(index) = target {
            self.select(graph, index);
            self.camera.pan += plot.center() - self.node_rect(index, canvas).center();
        }
        let hits = self.interact_nodes(ui, canvas, graph);
        let requested_node = self.paint_graph(ui, &painter, canvas, graph, display, hits);
        if let Some(minimap) = minimap {
            let visible = Rect::from_min_max(
                self.camera.graph_position(plot.min, canvas),
                self.camera.graph_position(plot.max, canvas),
            );
            if let Some(target) =
                minimap.show(ui, &self.layout, &self.layer_filter, NODE_SIZE, visible)
            {
                self.camera.pan +=
                    plot.center() - self.camera.screen_position(target.to_vec2(), canvas);
            }
        }
        self.show_transaction_group_toggle(ui, group_control, graph);
        match viewport_controls(ui, controls, !self.minimap_hidden) {
            Some(ViewportAction::ZoomOut) => {
                self.camera
                    .zoom_at(plot.center(), canvas, 1.0 / 1.25, min_zoom);
            }
            Some(ViewportAction::ZoomIn) => {
                self.camera.zoom_at(plot.center(), canvas, 1.25, min_zoom);
            }
            Some(ViewportAction::Fit) => self.camera = fit_camera,
            Some(ViewportAction::ToggleMinimap) => {
                self.minimap_hidden = !self.minimap_hidden;
                ui.ctx().request_repaint();
            }
            None => {}
        }
        if self.camera != previous_camera {
            ui.ctx().request_repaint();
        }
        if hint {
            ui.label(egui::RichText::new("Ziehen zum Verschieben  ·  Mausrad zum Zoomen  ·  Output anklicken für Details").small().color(theme::MUTED));
        }
        if compact && self.details_open {
            let style = ui.style().clone();
            let enabled = ui.is_enabled();
            let modal = egui::Modal::new(ui.scope_id().with("output_details"))
                .frame(theme::panel(theme::SURFACE))
                .show(ui.ctx(), |ui| {
                    ui.set_style(style);
                    if !enabled {
                        ui.disable();
                    }
                    ui.set_width(350.0);
                    ui.set_max_height((ui.ctx().content_rect().height() - 70.0).max(180.0));
                    self.show_details(ui, analysis, true, display)
                });
            if enabled {
                self.details_open = !(modal.inner.0 || modal.should_close());
                return (requested_node, modal.inner.1);
            }
        } else if !compact {
            self.details_open = false;
        }
        (requested_node, None)
    }

    fn show_transaction_group_toggle(&mut self, ui: &mut egui::Ui, rect: Rect, graph: &Ancestry) {
        let mut ui = viewport_overlay(ui, rect, "transaction_group_control");
        let enabled = self.layout.groups.iter().any(|group| {
            self.layer_filter
                .is_visible(graph.nodes()[group.first].layer)
        });
        if !enabled {
            ui.disable();
        }
        let button_rect = rect.shrink(VIEWPORT_BUTTON_GAP);
        let button = ui.put(
            button_rect,
            theme::toolbar_toggle("", enabled && self.group_transactions)
                .min_size(button_rect.size()),
        );
        if button.clicked() {
            self.group_transactions = !self.group_transactions;
            ui.ctx().request_repaint();
        }
        button.widget_info(|| {
            WidgetInfo::selected(
                Role::Button,
                enabled,
                self.group_transactions,
                TRANSACTION_GROUP_TOGGLE,
            )
        });
        let center = button.rect.center();
        let stroke = Stroke::new(1.5, ui.style().interact(&button).fg_stroke.color);
        let painter = ui.painter();
        painter.rect_stroke(
            Rect::from_center_size(center, vec2(18.0, 12.0)),
            2.0,
            stroke,
            StrokeKind::Inside,
        );
        for offset in [-4.0, 4.0] {
            painter.rect_filled(
                Rect::from_center_size(center + vec2(offset, 0.0), vec2(4.0, 4.0)),
                1.0,
                stroke.color,
            );
        }
        button
            .on_hover_text(TRANSACTION_GROUP_TOGGLE)
            .on_disabled_hover_text(
                "Keine benachbarten Outputs derselben Transaktion in einem sichtbaren Layer.",
            );
    }

    fn graph_bounds(&self) -> Rect {
        let mut first = GraphLayout::row_y(0) - NODE_SIZE.y / 2.0;
        let mut last =
            GraphLayout::row_y(self.layout.row_count.saturating_sub(1)) + NODE_SIZE.y / 2.0;
        let mut graph_width = self.layout.width + NODE_SIZE.x;
        if self.group_transactions && !self.layout.groups.is_empty() {
            first -= GROUP_TOP;
            graph_width += 2.0 * GROUP_PADDING;
        }
        last += NODE_TRACE_GAP + NODE_TRACE_SIZE;
        Rect::from_min_max(
            pos2(-graph_width / 2.0, first),
            pos2(graph_width / 2.0, last),
        )
    }

    fn node_rect(&self, index: usize, canvas: Rect) -> Rect {
        let center = self
            .camera
            .screen_position(self.layout.positions[index], canvas);
        Rect::from_center_size(center, NODE_SIZE * self.camera.zoom)
    }

    fn interact_nodes(
        &mut self,
        ui: &mut egui::Ui,
        canvas: Rect,
        graph: &Ancestry,
    ) -> Vec<NodeHit> {
        let plot = canvas_plot(canvas);
        let mut hits = Vec::new();
        for (index, node) in graph.nodes().iter().enumerate() {
            if !self.layer_filter.is_visible(node.layer) {
                continue;
            }
            let rect = self.node_rect(index, canvas);
            if !rect.intersects(plot) {
                continue;
            }
            let hit = ui.interact(
                rect.intersect(plot),
                ui.scope_id().with(("output", index)),
                Sense::click(),
            );
            if hit.clicked() && self.selected != Some(index) {
                self.select(graph, index);
                ui.ctx().request_repaint();
            }
            if hit.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            hits.push(NodeHit { index, rect, hit });
        }
        hits
    }
}

fn canvas_plot(canvas: Rect) -> Rect {
    Rect::from_min_max(canvas.left_top() + vec2(LAYER_LABEL_WIDTH, 0.0), canvas.max)
}

#[derive(Clone, Copy)]
enum ViewportAction {
    ZoomOut,
    ZoomIn,
    Fit,
    ToggleMinimap,
}

fn viewport_controls_rect(canvas: Rect) -> Rect {
    let size = vec2(
        4.0 * VIEWPORT_BUTTON_SIZE + 5.0 * VIEWPORT_BUTTON_GAP,
        VIEWPORT_BUTTON_SIZE + 2.0 * VIEWPORT_BUTTON_GAP,
    );
    let bottom_right = canvas.right_bottom() - vec2(8.0, 8.0);
    Rect::from_min_size(bottom_right - size, size)
}

fn transaction_group_control_rect(plot: Rect) -> Rect {
    let size = Vec2::splat(VIEWPORT_BUTTON_SIZE + 2.0 * VIEWPORT_BUTTON_GAP);
    Rect::from_min_size(plot.left_bottom() + vec2(8.0, -8.0 - size.y), size)
}

fn viewport_overlay(ui: &mut egui::Ui, rect: Rect, id: &str) -> egui::Ui {
    let ui = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect));
    // The overlay takes pointer input even in the gaps between buttons.
    ui.interact(
        rect,
        ui.scope_id().with("pointer_capture"),
        Sense::CLICK | Sense::DRAG,
    );
    ui.painter().rect(
        rect,
        8.0,
        theme::SURFACE,
        Stroke::new(1.0, theme::BORDER),
        StrokeKind::Inside,
    );
    ui
}

fn viewport_controls(
    ui: &mut egui::Ui,
    rect: Rect,
    minimap_visible: bool,
) -> Option<ViewportAction> {
    let mut ui = viewport_overlay(ui, rect, "viewport_controls");
    let buttons = [
        (ViewportAction::ToggleMinimap, MINIMAP_TOGGLE),
        (ViewportAction::ZoomOut, "Verkleinern"),
        (ViewportAction::ZoomIn, "Vergrössern"),
        (ViewportAction::Fit, "Einpassen"),
    ];
    let mut action = None;
    for (index, (candidate, label)) in buttons.into_iter().enumerate() {
        let left =
            VIEWPORT_BUTTON_GAP + index as f32 * (VIEWPORT_BUTTON_SIZE + VIEWPORT_BUTTON_GAP);
        let button_rect = Rect::from_min_size(
            rect.min + vec2(left, VIEWPORT_BUTTON_GAP),
            Vec2::splat(VIEWPORT_BUTTON_SIZE),
        );
        let minimap_toggle = matches!(candidate, ViewportAction::ToggleMinimap);
        let widget = if minimap_toggle {
            theme::toolbar_toggle("", minimap_visible)
        } else {
            egui::Button::new("")
        };
        let button = ui.put(button_rect, widget.min_size(button_rect.size()));
        button.widget_info(|| {
            if minimap_toggle {
                WidgetInfo::selected(Role::Button, true, minimap_visible, label)
            } else {
                WidgetInfo::labeled(Role::Button, true, label)
            }
        });
        let stroke = Stroke::new(1.5, ui.style().interact(&button).fg_stroke.color);
        paint_viewport_icon(ui.painter(), button.rect.center(), candidate, stroke);
        let tooltip = if minimap_toggle && minimap_visible {
            "Minimap ausblenden"
        } else {
            label
        };
        if button.on_hover_text(tooltip).clicked() {
            action = Some(candidate);
        }
    }
    action
}

fn paint_viewport_icon(painter: &Painter, center: Pos2, action: ViewportAction, stroke: Stroke) {
    match action {
        ViewportAction::ZoomOut | ViewportAction::ZoomIn => {
            let lens = center - vec2(1.5, 1.5);
            painter.circle_stroke(lens, 5.0, stroke);
            painter.line_segment([lens + vec2(3.5, 3.5), center + vec2(6.5, 6.5)], stroke);
            painter.line_segment([lens - vec2(2.5, 0.0), lens + vec2(2.5, 0.0)], stroke);
            if matches!(action, ViewportAction::ZoomIn) {
                painter.line_segment([lens - vec2(0.0, 2.5), lens + vec2(0.0, 2.5)], stroke);
            }
        }
        ViewportAction::Fit => {
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let corner = center + vec2(6.5 * x, 6.5 * y);
                painter.line_segment([corner, corner - vec2(4.0 * x, 0.0)], stroke);
                painter.line_segment([corner, corner - vec2(0.0, 4.0 * y)], stroke);
            }
        }
        ViewportAction::ToggleMinimap => {
            painter.rect_stroke(
                Rect::from_center_size(center, vec2(16.0, 12.0)),
                2.0,
                stroke,
                StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_size(center + vec2(0.0, -1.0), vec2(5.0, 4.0)),
                0.0,
                stroke,
                StrokeKind::Inside,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitting_keeps_the_graph_clear_of_the_viewport_controls() {
        let view = GraphView {
            layout: GraphLayout {
                positions: vec![vec2(392.0, GraphLayout::row_y(4))],
                row_count: 5,
                width: 784.0,
                ..GraphLayout::default()
            },
            ..GraphView::default()
        };
        let canvas = Rect::from_min_size(Pos2::ZERO, vec2(600.0, 300.0));
        let controls = viewport_controls_rect(canvas);
        let bounds = view.graph_bounds();
        let minimap = GraphMinimap::new(canvas_plot(canvas), controls, bounds).unwrap();
        let group_control = transaction_group_control_rect(canvas_plot(canvas));
        let overlays = [group_control, controls.union(minimap.panel)];
        let camera = Camera::fit(canvas, overlays, bounds);
        let fitted_bounds = Rect::from_min_max(
            camera.screen_position(bounds.min.to_vec2(), canvas),
            camera.screen_position(bounds.max.to_vec2(), canvas),
        );

        assert!(canvas.contains_rect(fitted_bounds));
        assert!(
            overlays
                .iter()
                .all(|overlay| !overlay.intersects(fitted_bounds))
        );
    }
}
