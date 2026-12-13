use num_bigint::BigUint;

use crate::{Ancestry, ancestry::predecessors};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PathStatistics {
    pub shortest: usize,
    pub longest: usize,
    pub count: BigUint,
    pub roots: Vec<RootPaths>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootPaths {
    pub node_index: usize,
    pub shortest: usize,
    pub longest: usize,
    pub count: BigUint,
}

impl Ancestry {
    /// Counts the known paths to the selected node, including any zero-edge path.
    pub fn path_statistics(&self, target: usize) -> Option<PathStatistics> {
        let nodes = self.nodes();
        let target_output = &nodes.get(target)?.output;
        let mut order: Vec<_> = (0..nodes.len())
            .filter(|&index| nodes[index].output.block_height >= target_output.block_height)
            .collect();
        // Every edge leads to an older block or an earlier transaction in the same block.
        order.sort_unstable_by_key(|&index| {
            let output = &nodes[index].output;
            (output.block_height, output.id.transaction.position)
        });

        let mut paths: Vec<Option<RootPaths>> = vec![None; nodes.len()];
        let mut statistics = PathStatistics {
            shortest: nodes[target].layer,
            ..PathStatistics::default()
        };
        for index in order {
            let mut paths_from_node = RootPaths {
                node_index: index,
                shortest: if index == target { 0 } else { usize::MAX },
                longest: 0,
                count: BigUint::from(u32::from(index == target)),
            };
            let node = &nodes[index];
            for predecessor in predecessors(node).filter_map(|index| paths[index].as_ref()) {
                paths_from_node.count += &predecessor.count;
                paths_from_node.shortest = paths_from_node.shortest.min(predecessor.shortest + 1);
                paths_from_node.longest = paths_from_node.longest.max(predecessor.longest + 1);
            }
            if paths_from_node.count.bits() == 0 {
                continue;
            }
            if node.is_root {
                statistics.count += &paths_from_node.count;
                statistics.longest = statistics.longest.max(paths_from_node.longest);
                statistics.roots.push(paths_from_node.clone());
            }
            paths[index] = Some(paths_from_node);
        }
        statistics
            .roots
            .sort_unstable_by_key(|root| root.node_index);
        Some(statistics)
    }
}
