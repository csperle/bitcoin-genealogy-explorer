use bitcoin_genealogy_explorer::Ancestry;
use eframe::egui::{Vec2, vec2};

use super::output_format;

const FIRST_ROW: f32 = 68.0;
const ROW_SPACING: f32 = 112.0;
pub(super) const COLUMN_SPACING: f32 = 196.0;

#[derive(Clone, Copy, Default)]
pub(super) struct EdgeCounts {
    pub(super) to_predecessors: usize,
    pub(super) from_spenders: usize,
}

pub(super) struct TransactionGroup {
    pub(super) first: usize,
    pub(super) last: usize,
    pub(super) label: String,
}

#[derive(Default)]
pub(super) struct GraphLayout {
    pub(super) positions: Vec<Vec2>,
    pub(super) row_count: usize,
    pub(super) row_lengths: Vec<usize>,
    pub(super) width: f32,
    pub(super) groups: Vec<TransactionGroup>,
    pub(super) shared_ancestors: Vec<bool>,
    pub(super) edge_counts: Vec<EdgeCounts>,
}

impl GraphLayout {
    pub(super) fn new(graph: &Ancestry) -> Self {
        let nodes = graph.nodes();
        let row_count = nodes.iter().map(|node| node.layer + 1).max().unwrap_or(0);
        let mut rows = vec![Vec::new(); row_count];
        for (index, node) in nodes.iter().enumerate() {
            rows[node.layer].push(index);
        }
        let width = rows
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or(1)
            .saturating_sub(1) as f32
            * COLUMN_SPACING;
        let mut positions = vec![Vec2::ZERO; nodes.len()];
        let mut groups = Vec::new();
        for (layer, row) in rows.iter().enumerate() {
            let center = (row.len() as f32 - 1.0) / 2.0;
            for (column, &index) in row.iter().enumerate() {
                let x = (column as f32 - center) * COLUMN_SPACING;
                positions[index] = vec2(x, Self::row_y(layer));
            }
            for run in row.chunk_by(|&left, &right| {
                nodes[left].output.id.transaction == nodes[right].output.id.transaction
            }) {
                if let [first, .., last] = *run {
                    groups.push(TransactionGroup {
                        first,
                        last,
                        label: format!(
                            "TXID {}",
                            output_format::short_txid(nodes[first].output.txid)
                        ),
                    });
                }
            }
        }
        let mut edge_counts = vec![EdgeCounts::default(); nodes.len()];
        for (source, destination) in graph.edges() {
            edge_counts[source].to_predecessors += 1;
            edge_counts[destination].from_spenders += 1;
        }
        Self {
            positions,
            row_count,
            row_lengths: rows.iter().map(Vec::len).collect(),
            width,
            groups,
            shared_ancestors: graph.shared_ancestors(),
            edge_counts,
        }
    }

    pub(super) fn row_y(layer: usize) -> f32 {
        FIRST_ROW + layer as f32 * ROW_SPACING
    }
}
