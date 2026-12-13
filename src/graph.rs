#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NodeKind {
    Root,
    Ancestor,
    Coinbase,
}

pub(crate) struct Node {
    pub(crate) label: &'static str,
    pub(crate) txid: &'static str,
    pub(crate) output_index: u32,
    pub(crate) layer: usize,
    pub(crate) kind: NodeKind,
}

pub(crate) struct Graph {
    pub(crate) nodes: &'static [Node],
    // Edges use indices into `nodes`, from the examined output to its predecessor.
    pub(crate) edges: &'static [(usize, usize)],
}

impl Graph {
    pub(crate) fn example() -> Self {
        Self {
            nodes: &[
                Node {
                    label: "Ausgang A",
                    txid: "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1",
                    output_index: 0,
                    layer: 0,
                    kind: NodeKind::Root,
                },
                Node {
                    label: "Ausgang B",
                    txid: "b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2",
                    output_index: 1,
                    layer: 0,
                    kind: NodeKind::Root,
                },
                Node {
                    label: "Gemeinsamer Vorfahr",
                    txid: "c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3",
                    output_index: 0,
                    layer: 1,
                    kind: NodeKind::Ancestor,
                },
                Node {
                    label: "Weiterer Vorfahr",
                    txid: "d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4d4",
                    output_index: 2,
                    layer: 1,
                    kind: NodeKind::Ancestor,
                },
                Node {
                    label: "Coinbase",
                    txid: "e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5",
                    output_index: 0,
                    layer: 2,
                    kind: NodeKind::Coinbase,
                },
            ],
            edges: &[(0, 2), (1, 2), (1, 3), (2, 4), (3, 4)],
        }
    }

    pub(crate) fn last_layer(&self) -> usize {
        self.nodes.iter().map(|node| node.layer).max().unwrap_or(0)
    }

    pub(crate) fn visible_nodes(&self, layer: usize) -> impl Iterator<Item = (usize, &Node)> {
        self.nodes
            .iter()
            .enumerate()
            .filter(move |(_, node)| node.layer <= layer)
    }

    pub(crate) fn visible_edges(&self, layer: usize) -> impl Iterator<Item = (usize, usize)> {
        self.edges.iter().copied().filter(move |&(from, to)| {
            self.nodes[from].layer <= layer && self.nodes[to].layer <= layer
        })
    }
}
