use bitcoin_genealogy_explorer::{Output, has_ambiguous_mainnet_txid};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum BlockExplorer {
    #[default]
    MempoolSpace,
}

pub(super) struct OutputLinks {
    pub transaction: Option<String>,
    pub block: String,
}

impl BlockExplorer {
    pub(super) const OPTIONS: [Self; 1] = [Self::MempoolSpace];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::MempoolSpace => "mempool.space",
        }
    }

    pub(super) fn output_links(self, output: &Output) -> OutputLinks {
        match self {
            Self::MempoolSpace => OutputLinks {
                transaction: (!has_ambiguous_mainnet_txid(output.coinbase, output.block_height))
                    .then(|| format!("https://mempool.space/tx/{}", hex::encode(output.txid))),
                block: format!(
                    "https://mempool.space/block/{}",
                    hex::encode(output.id.transaction.block_hash)
                ),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use bitcoin_genealogy_explorer::{HistoricalTransaction, OutputId};

    use super::*;

    #[test]
    fn links_each_occurrence_of_a_reused_txid_to_its_own_block() {
        let explorer = BlockExplorer::default();
        let mut output = Output {
            id: OutputId {
                transaction: HistoricalTransaction {
                    block_hash: [1; 32],
                    position: 0,
                },
                index: 0,
            },
            txid: [3; 32],
            block_height: 91_812,
            coinbase: true,
            metadata: Default::default(),
        };
        for (block_height, block_hash) in [(91_812, [1; 32]), (91_842, [2; 32])] {
            output.block_height = block_height;
            output.id.transaction.block_hash = block_hash;
            let links = explorer.output_links(&output);
            assert_eq!(links.transaction, None);
            assert_eq!(
                links.block,
                format!("https://mempool.space/block/{}", hex::encode(block_hash)),
            );
        }
        output.coinbase = false;
        assert_eq!(
            explorer.output_links(&output).transaction,
            Some(format!(
                "https://mempool.space/tx/{}",
                hex::encode(output.txid)
            )),
        );
    }
}
