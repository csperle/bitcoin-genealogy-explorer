use super::{DisplayTimeZone, output_format};
use bitcoin_genealogy_explorer::Node;
use bitcoin_genealogy_explorer::transaction_pattern::TransactionPatternKind;

const SHARED_ANCESTOR_LABEL: &str = "Gemeinsamer Vorfahr";

pub(super) struct NodeLabel {
    pub identity: String,
    pub label: String,
    pub caption: String,
    pub spend_label: Option<&'static str>,
    pub root_role: Option<String>,
    pub input_count: Option<String>,
    pub detail: bool,
    pub description: String,
    pub pattern: Option<TransactionPatternKind>,
}

impl NodeLabel {
    pub(super) fn new(
        node: &Node,
        time_zone: &DisplayTimeZone,
        scale: f32,
        highlighted: bool,
    ) -> Self {
        let identity = output_format::short_identity(&node.output);
        let index_label = output_index(node);
        let mut label = output_name(node, &identity, &index_label);
        if highlighted {
            label.push_str(" · ");
            label.push_str(SHARED_ANCESTOR_LABEL);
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
        let mut description = if detail {
            block_time
        } else {
            format!("{identity}\n{caption}")
        };
        if let Some(role) = &root_role {
            description.push('\n');
            description.push_str(role);
        }
        if !detail && highlighted {
            description.push('\n');
            description.push_str(SHARED_ANCESTOR_LABEL);
        }
        if !node.output.coinbase {
            let count = input_count.as_deref().unwrap_or("Input-Anzahl unbekannt");
            description.push('\n');
            description.push_str(count);
        }
        let pattern = node
            .output
            .metadata
            .transaction_pattern
            .as_deref()
            .and_then(|pattern| pattern.visible_kind());
        if let Some(kind) = pattern {
            description.push_str("\nTransaktionsmuster: ");
            description.push_str(output_format::pattern_label(kind));
        }
        Self {
            identity,
            label,
            caption,
            spend_label,
            root_role,
            input_count,
            detail,
            description,
            pattern,
        }
    }
}

pub(super) fn node_name(node: &Node) -> String {
    output_name(
        node,
        &output_format::short_identity(&node.output),
        &output_index(node),
    )
}

fn output_name(node: &Node, identity: &str, index_label: &str) -> String {
    let block = output_format::number(node.output.block_height);
    let position = output_format::number(node.output.id.transaction.position);
    format!("{identity} · {index_label} · Block {block} · Position {position}")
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

pub(super) fn node_metadata(node: &Node) -> [String; 2] {
    let output = &node.output;
    let amount = output
        .metadata
        .value_sat
        .map(output_format::btc)
        .unwrap_or_else(|| "Betrag unbekannt".to_owned());
    let block = format!("Block {}", output_format::number(output.block_height));
    [amount, block]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_and_detailed_labels_keep_accessible_output_information() {
        let graph = crate::example::graph();
        let root = &graph.nodes()[0];
        let zone = DisplayTimeZone::named("UTC");
        let compact = NodeLabel::new(root, &zone, 0.89, true);
        let detailed = NodeLabel::new(root, &zone, 0.9, true);
        assert_eq!(compact.label, detailed.label);
        assert!(compact.label.ends_with(SHARED_ANCESTOR_LABEL));
        assert!(compact.description.contains(&compact.caption));
        assert!(compact.description.contains("Ausgangs-Output"));
        assert!(
            compact
                .description
                .ends_with("Gemeinsamer Vorfahr\n2 Inputs")
        );
        assert!(detailed.description.contains("Ausgangs-Output"));
        assert!(detailed.description.ends_with("2 Inputs"));
    }
}
