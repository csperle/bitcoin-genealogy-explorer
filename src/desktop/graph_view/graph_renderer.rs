use super::graph_node_label::{NodeLabel, node_metadata, node_name};
use super::*;
use bitcoin_genealogy_explorer::{Inspection, Node};

impl GraphView {
    pub(super) fn paint_graph(
        &self,
        ui: &mut egui::Ui,
        painter: &Painter,
        canvas: Rect,
        graph: &Ancestry,
        display: DisplayOptions<'_>,
        hits: Vec<NodeHit>,
    ) -> Option<usize> {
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
            return None;
        }

        if self.group_transactions {
            self.paint_transaction_groups(&graph_painter, canvas, plot, graph);
        }

        self.paint_edges(&graph_painter, canvas, plot, graph);
        for hit in &hits {
            self.paint_node(&graph_painter, canvas, graph, display.time_zone, hit);
        }

        let mut buttons = ui.new_child(egui::UiBuilder::new().id_salt("node_trace").max_rect(plot));
        buttons.set_clip_rect(graph_painter.clip_rect());
        if !display.can_fetch {
            buttons.disable();
        }
        let mut requested_node = None;
        for hit in hits {
            let node = &graph.nodes()[hit.index];
            if !node.inspection.is_complete()
                && self.node_trace_button(&mut buttons, hit.index, hit.rect, node)
            {
                requested_node = Some(hit.index);
            }
        }
        requested_node
    }

    fn node_trace_button(
        &self,
        ui: &mut egui::Ui,
        index: usize,
        node_rect: Rect,
        node: &Node,
    ) -> bool {
        const LABEL: &str = "Inputs untersuchen";
        let scale = self.camera.zoom.min(1.0);
        let size = NODE_TRACE_SIZE * scale;
        let center = node_rect.center_bottom() + vec2(0.0, NODE_TRACE_GAP * scale + size / 2.0);
        let rect = Rect::from_center_size(center, Vec2::splat(size));
        if !ui.is_rect_visible(rect) {
            return false;
        }
        let button = ui.interact(rect, ui.scope_id().with(index), Sense::click());
        button.widget_info(|| {
            WidgetInfo::labeled(
                Role::Button,
                button.enabled(),
                format!("{LABEL} · {}", node_name(node)),
            )
        });
        let visuals = ui.style().interact(&button);
        let stroke = Stroke::new((1.4 * scale).max(0.8), visuals.fg_stroke.color);
        let painter = ui.painter();
        painter.rect(
            rect,
            4.0 * scale,
            visuals.weak_bg_fill,
            visuals.bg_stroke,
            StrokeKind::Inside,
        );
        painter.line_segment(
            [
                center + vec2(0.0, -5.0) * scale,
                center + vec2(0.0, 4.0) * scale,
            ],
            stroke,
        );
        painter.add(egui::Shape::line(
            [vec2(-4.0, 0.0), vec2(0.0, 4.0), vec2(4.0, 0.0)]
                .map(|offset| center + offset * scale)
                .to_vec(),
            stroke,
        ));
        let clicked = button.clicked();
        button
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(LABEL)
            .on_disabled_hover_text("Input-Abruf derzeit nicht verfügbar.");
        clicked
    }

    fn paint_node(
        &self,
        graph_painter: &Painter,
        canvas: Rect,
        graph: &Ancestry,
        time_zone: &DisplayTimeZone,
        node_hit: &NodeHit,
    ) {
        let index = node_hit.index;
        let rect = node_hit.rect;
        let hit = &node_hit.hit;
        let plot = canvas_plot(canvas);
        let node = &graph.nodes()[index];
        let selected = self.selected == Some(index);
        let highlighted = self.highlight_shared_ancestors && self.layout.shared_ancestors[index];
        let scale = self.camera.zoom;
        let NodeLabel {
            identity,
            label,
            caption,
            spend_label,
            root_role,
            input_count,
            detail,
            description,
            pattern,
        } = NodeLabel::new(node, time_zone, scale, highlighted);
        hit.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &label));
        hit.ctx
            .accesskit_node_builder(hit.id, |builder| builder.set_description(description));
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
                caption_galley =
                    text_painter.layout_no_wrap(caption, FontId::proportional(fitted_size), accent);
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
                if let Some(kind) = pattern {
                    let center = rect.right_center() + vec2(-18.0, amount_offset + 13.0) * scale;
                    pattern_symbol::paint(&text_painter, center, scale, kind);
                }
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
                return;
            }
            let count = graph_painter.layout_no_wrap(
                input_count.unwrap_or_else(|| "? Inputs".to_owned()),
                FontId::proportional(11.0 * scale),
                theme::MUTED,
            );
            let anchor = rect.center_bottom() + vec2(0.0, 8.0) * scale;
            let right =
                Align2::LEFT_CENTER.anchor_size(anchor + vec2(10.0, 0.0) * scale, count.size());
            let left =
                Align2::RIGHT_CENTER.anchor_size(anchor - vec2(10.0, 0.0) * scale, count.size());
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
                        left_crossings + usize::from(left.intersects_ray(rect.center(), direction)),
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

    fn paint_edges(&self, graph_painter: &Painter, canvas: Rect, plot: Rect, graph: &Ancestry) {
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

pub(super) fn paint_ancestor_marker(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    color: egui::Color32,
) {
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
