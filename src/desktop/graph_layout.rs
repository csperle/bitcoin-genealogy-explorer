use bitcoin_genealogy_explorer::Ancestry;
use eframe::egui::{Vec2, vec2};

const FIRST_ROW: f32 = 68.0;
const ROW_SPACING: f32 = 112.0;
const COLUMN_SPACING: f32 = 196.0;

#[derive(Default)]
pub(super) struct GraphLayout {
    pub(super) positions: Vec<Vec2>,
    pub(super) row_count: usize,
    pub(super) width: f32,
}

impl GraphLayout {
    pub(super) fn new(graph: &Ancestry) -> Self {
        let row_count = graph
            .nodes()
            .iter()
            .map(|node| node.layer + 1)
            .max()
            .unwrap_or(0);
        let mut row_lengths = vec![0_usize; row_count];
        for node in graph.nodes() {
            row_lengths[node.layer] += 1;
        }
        let width = row_lengths
            .iter()
            .max()
            .copied()
            .unwrap_or(1)
            .saturating_sub(1) as f32
            * COLUMN_SPACING;
        let mut next_column = vec![0_usize; row_count];
        let positions = graph
            .nodes()
            .iter()
            .map(|node| {
                let column = &mut next_column[node.layer];
                let center = (row_lengths[node.layer] - 1) as f32 / 2.0;
                let x = (*column as f32 - center) * COLUMN_SPACING;
                *column += 1;
                vec2(x, Self::row_y(node.layer))
            })
            .collect();
        Self {
            positions,
            row_count,
            width,
        }
    }

    pub(super) fn row_y(layer: usize) -> f32 {
        FIRST_ROW + layer as f32 * ROW_SPACING
    }
}
