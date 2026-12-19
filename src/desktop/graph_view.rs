use eframe::egui::{
    self, Align2, FontId, Painter, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Vec2, WidgetInfo,
    pos2, vec2,
};

use bitcoin_genealogy_explorer::{Analysis, Ancestry, Inspection, Node, PathStatistics};

use super::{
    DisplayOptions, analysis_statistics, browser::Link, display_time::DisplayTimeZone,
    graph_layer_filter::GraphLayerFilter, graph_layout::GraphLayout, graph_minimap::GraphMinimap,
    graph_search::GraphSearch, output_details, output_format, theme,
};

const NODE_SIZE: Vec2 = vec2(174.0, 82.0);
const GROUP_TOP: f32 = 21.0;
const GROUP_PADDING: f32 = 6.0;
const INPUT_LABEL_HEIGHT: f32 = 15.0;
const LAYER_LABEL_WIDTH: f32 = 60.0;
const VIEWPORT_BUTTON_SIZE: f32 = 30.0;
const VIEWPORT_BUTTON_GAP: f32 = 4.0;
const MINIMAP_TOGGLE: &str = "Minimap anzeigen";
const TRANSACTION_GROUP_TOGGLE: &str = "Nach Transaktion gruppieren";
const SHARED_ANCESTOR_TOGGLE: &str = "Gemeinsame Vorfahren hervorheben";
const SHARED_ANCESTOR_LABEL: &str = "Gemeinsamer Vorfahr";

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
        paint_ancestor_marker(ui.painter(), center + vec2(0.0, 3.0), 3.5, color);
        button.on_hover_text(SHARED_ANCESTOR_TOGGLE);
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        analysis: &Analysis,
        compact: bool,
        target: Option<usize>,
        display: DisplayOptions<'_>,
    ) -> Option<Link> {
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
        let fit_camera = Self::fit_camera(canvas, [group_control, right_overlay], bounds);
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
        self.paint_graph(ui, &painter, canvas, graph, display.time_zone);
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
                return modal.inner.1;
            }
        } else if !compact {
            self.details_open = false;
        }
        None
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
        last += INPUT_LABEL_HEIGHT;
        Rect::from_min_max(
            pos2(-graph_width / 2.0, first),
            pos2(graph_width / 2.0, last),
        )
    }

    fn fit_camera(canvas: Rect, overlays: [Rect; 2], bounds: Rect) -> Camera {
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
        time_zone: &DisplayTimeZone,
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
            if !self.layer_filter.is_visible(layer) {
                continue;
            }
            let row = GraphLayout::row_y(layer);
            let y = self.camera.screen_position(vec2(0.0, row), canvas).y;
            if y < canvas.top() + 10.0 || y > canvas.bottom() - 10.0 {
                continue;
            }
            painter.text(
                pos2(rail.center().x, y),
                Align2::CENTER_CENTER,
                format!("Layer {}", output_format::number(layer)),
                FontId::proportional(11.0),
                theme::MUTED,
            );
            graph_painter.hline(plot.x_range(), y, Stroke::new(1.0, theme::GRAPH_GUIDE));
        }

        if self.layer_filter.hides_all(self.layout.row_count) {
            ui.put(
                Rect::from_center_size(plot.center(), vec2(plot.width(), 28.0)),
                egui::Label::new(egui::RichText::new("Alle Layer sind ausgeblendet.").weak())
                    .halign(egui::Align::Center),
            );
            return;
        }

        if self.group_transactions {
            self.paint_transaction_groups(&graph_painter, canvas, plot, graph);
        }

        for (source, destination) in graph.edges() {
            if !self.layer_filter.is_visible(graph.nodes()[source].layer)
                || !self
                    .layer_filter
                    .is_visible(graph.nodes()[destination].layer)
            {
                continue;
            }
            let from = self.node_rect(source, canvas);
            let to = self.node_rect(destination, canvas);
            if !from.union(to).intersects(plot) {
                continue;
            }
            let highlighted = self.selected == Some(source) || self.selected == Some(destination);
            let color = if highlighted {
                theme::HIGHLIGHTED_EDGE
            } else {
                theme::GRAPH_EDGE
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
            let selected = self.selected == Some(index);
            let highlighted =
                self.highlight_shared_ancestors && self.layout.shared_ancestors[index];
            let identity = output_format::short_identity(&node.output);
            let index_label = output_index(node);
            let block = output_format::number(node.output.block_height);
            let position = output_format::number(node.output.id.transaction.position);
            hit.widget_info(|| {
                let mut label =
                    format!("{identity} · {index_label} · Block {block} · Position {position}");
                if highlighted {
                    label.push_str(" · ");
                    label.push_str(SHARED_ANCESTOR_LABEL);
                }
                WidgetInfo::selected(Role::Button, true, selected, label)
            });
            let (fill, highlight_fill, accent) = if node.output.coinbase {
                (
                    theme::SUCCESS_SURFACE,
                    theme::SHARED_COINBASE_SURFACE,
                    theme::SUCCESS,
                )
            } else if node.is_root {
                (theme::ROOT_SURFACE, theme::SHARED_ROOT_SURFACE, theme::ROOT)
            } else {
                (theme::SURFACE, theme::SHARED_ANCESTOR_SURFACE, theme::MUTED)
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
                if highlighted { highlight_fill } else { fill },
                border,
                StrokeKind::Inside,
            );
            let scale = self.camera.zoom;
            let marker = rect.left_center() + vec2(12.0 * scale, 0.0);
            let marker_color = match &node.inspection {
                Inspection::Unavailable | Inspection::Inconsistent => theme::ERROR,
                Inspection::Inputs(_) if !node.inspection.is_complete() => theme::ACCENT,
                _ => accent,
            };
            if matches!(node.inspection, Inspection::Pending) {
                graph_painter.circle_stroke(marker, 3.0 * scale, Stroke::new(scale, marker_color));
            } else {
                graph_painter.circle_filled(marker, 3.0 * scale, marker_color);
            }
            let spend_label = node
                .is_root
                .then(|| output_format::spend_status_label(node.spend_status));
            let root_role = spend_label.map(|status| format!("Ausgangs-Output · {status}"));
            let block_time = node.output.metadata.block_time.map_or_else(
                || "Zeit unbekannt".to_owned(),
                |seconds| {
                    let (date, time) = time_zone.date_and_time(seconds);
                    format!("{date} {time}")
                },
            );
            let caption = format!("{index_label} · {block_time}");
            let input_count = input_count_label(node);
            let detail = scale >= 0.9;
            let tooltip = (!detail).then(|| {
                [
                    Some(identity.as_str()),
                    Some(caption.as_str()),
                    root_role.as_deref(),
                    highlighted.then_some(SHARED_ANCESTOR_LABEL),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("\n")
            });
            ui.ctx().accesskit_node_builder(hit.id, |builder| {
                let mut description = tooltip.clone().unwrap_or_else(|| block_time.clone());
                if detail && let Some(role) = &root_role {
                    description.push('\n');
                    description.push_str(role);
                }
                if node.output.coinbase {
                    builder.set_description(description);
                } else {
                    let count = input_count.as_deref().unwrap_or("Input-Anzahl unbekannt");
                    builder.set_description(format!("{description}\n{count}"));
                }
            });
            if let Some(tooltip) = tooltip {
                hit.on_hover_text(tooltip);
            }
            if scale >= 0.65 {
                let text_start = rect.left_center() + vec2(22.0 * scale, 0.0);
                let text_painter = graph_painter.with_clip_rect(rect.shrink(4.0 * scale));
                let title_offset = if detail {
                    -28.0
                } else if node.is_root {
                    -19.0
                } else {
                    -8.0
                };
                text_painter.text(
                    text_start + vec2(0.0, title_offset * scale),
                    Align2::LEFT_CENTER,
                    &identity,
                    FontId::monospace(13.0 * scale),
                    theme::TEXT,
                );
                let caption_offset = if detail {
                    -13.0
                } else if node.is_root {
                    0.0
                } else {
                    10.0
                };
                let caption_anchor = text_start + vec2(0.0, caption_offset * scale);
                let caption_size = 11.0 * scale;
                let caption_width = rect.right() - 4.0 * scale - caption_anchor.x;
                let mut caption_galley = text_painter.layout_no_wrap(
                    caption.clone(),
                    FontId::proportional(caption_size),
                    accent,
                );
                if caption_galley.size().x > caption_width {
                    let fitted_size = caption_size * caption_width / caption_galley.size().x;
                    caption_galley = text_painter.layout_no_wrap(
                        caption,
                        FontId::proportional(fitted_size),
                        accent,
                    );
                }
                text_painter.galley(
                    Align2::LEFT_CENTER
                        .anchor_size(caption_anchor, caption_galley.size())
                        .min,
                    caption_galley,
                    accent,
                );
                if detail {
                    let [amount, block] = node_metadata(node);
                    let amount_offset = if node.is_root { 13.0 } else { 3.0 };
                    for (offset, text, color) in [
                        (0.0, root_role.as_deref(), theme::MUTED),
                        (amount_offset, Some(amount.as_str()), theme::TEXT),
                        (amount_offset + 13.0, Some(block.as_str()), theme::TEXT),
                    ] {
                        if let Some(text) = text {
                            text_painter.text(
                                text_start + vec2(0.0, offset * scale),
                                Align2::LEFT_CENTER,
                                text,
                                FontId::proportional(11.0 * scale),
                                color,
                            );
                        }
                    }
                }
                if !detail && let Some(status) = spend_label {
                    text_painter.text(
                        text_start + vec2(0.0, 18.0 * scale),
                        Align2::LEFT_CENTER,
                        status,
                        FontId::proportional(11.0 * scale),
                        theme::MUTED,
                    );
                }
                if node.output.coinbase {
                    continue;
                }
                let count = graph_painter.layout_no_wrap(
                    input_count.unwrap_or_else(|| "? Inputs".to_owned()),
                    FontId::proportional(11.0 * scale),
                    theme::MUTED,
                );
                let anchor = rect.center_bottom() + vec2(0.0, 8.0) * scale;
                let right =
                    Align2::LEFT_CENTER.anchor_size(anchor + vec2(10.0, 0.0) * scale, count.size());
                let left = Align2::RIGHT_CENTER
                    .anchor_size(anchor - vec2(10.0, 0.0) * scale, count.size());
                let [right_crossings, left_crossings] = node
                    .inputs()
                    .into_iter()
                    .flatten()
                    .filter_map(|input| input.predecessor.ok())
                    .filter(|&target| self.layer_filter.is_visible(graph.nodes()[target].layer))
                    .fold([0, 0], |[right_crossings, left_crossings], target| {
                        let direction =
                            (self.node_rect(target, canvas).center() - rect.center()).normalized();
                        [
                            right_crossings
                                + usize::from(right.intersects_ray(rect.center(), direction)),
                            left_crossings
                                + usize::from(left.intersects_ray(rect.center(), direction)),
                        ]
                    });
                let text_rect = if left_crossings < right_crossings && plot.contains_rect(left) {
                    left
                } else {
                    right
                };
                let label_rect = text_rect.expand2(vec2(2.0 * scale, 0.0));
                graph_painter.rect_filled(label_rect, 2.0 * scale, theme::CANVAS);
                graph_painter.galley(text_rect.min, count, theme::MUTED);
            }
        }
    }
    fn paint_transaction_groups(
        &self,
        painter: &Painter,
        canvas: Rect,
        plot: Rect,
        graph: &Ancestry,
    ) {
        let scale = self.camera.zoom;
        for group in &self.layout.groups {
            if !self
                .layer_filter
                .is_visible(graph.nodes()[group.first].layer)
            {
                continue;
            }
            let nodes = self
                .node_rect(group.first, canvas)
                .union(self.node_rect(group.last, canvas));
            let frame = Rect::from_min_max(
                nodes.min - vec2(GROUP_PADDING, GROUP_TOP) * scale,
                nodes.max + Vec2::splat(GROUP_PADDING * scale),
            );
            if frame.intersects(plot) {
                painter.rect(
                    frame,
                    8.0 * scale,
                    theme::SURFACE.gamma_multiply(0.55),
                    Stroke::new(1.0, theme::BORDER),
                    StrokeKind::Inside,
                );
                if scale >= 0.65 {
                    painter.text(
                        frame.left_top() + vec2(7.0, 10.0) * scale,
                        Align2::LEFT_CENTER,
                        &group.label,
                        FontId::monospace(10.0 * scale),
                        theme::MUTED,
                    );
                }
            }
        }
    }
}

fn paint_ancestor_marker(painter: &Painter, center: Pos2, radius: f32, color: egui::Color32) {
    painter.add(egui::Shape::convex_polygon(
        vec![
            center + vec2(0.0, -radius),
            center + vec2(radius, 0.0),
            center + vec2(0.0, radius),
            center + vec2(-radius, 0.0),
        ],
        color,
        Stroke::NONE,
    ));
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

fn output_index(node: &Node) -> String {
    format!("Output #{}", output_format::number(node.output.id.index))
}

fn input_count_label(node: &Node) -> Option<String> {
    node.inputs()
        .map(<[_]>::len)
        .or(node.output.metadata.input_count)
        .map(|count| output_format::quantity(count, "Input", "Inputs"))
}

fn node_metadata(node: &Node) -> [String; 2] {
    let output = &node.output;
    let amount = output
        .metadata
        .value_sat
        .map(output_format::btc)
        .unwrap_or_else(|| "Betrag unbekannt".to_owned());
    let block = format!("Block {}", output_format::number(output.block_height));
    [amount, block]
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

    fn graph_position(self, position: Pos2, canvas: Rect) -> Pos2 {
        ((position - self.screen_position(Vec2::ZERO, canvas)) / self.zoom).to_pos2()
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
        let camera = GraphView::fit_camera(canvas, overlays, bounds);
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
