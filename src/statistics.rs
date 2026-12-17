use std::collections::{BTreeMap, HashMap, HashSet};

use bitcoin::blockdata::constants::SUBSIDY_HALVING_INTERVAL;
use chrono::{DateTime, Datelike};

use crate::{Ancestry, Inspection, Output, SpendStatus};

/// Counts for the outputs and input references currently known to the analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GraphStatistics {
    pub root_outputs: usize,
    pub root_spend_counts: RootSpendCounts,
    /// The sum for the known starting outputs, if each has a known value.
    pub received_sat: Option<u128>,
    /// The sum for starting outputs known to be unspent, if each has a known value.
    pub unspent_sat: Option<u128>,
    pub outputs: usize,
    pub transactions: usize,
    pub addresses: usize,
    pub edges: usize,
    /// Successfully inspected non-coinbase outputs.
    pub inspected: usize,
    pub pending: usize,
    pub unresolved: usize,
    /// Unresolved references across the inspected outputs, counting each output separately.
    pub open_inputs: usize,
    pub coinbase_outputs: usize,
    pub coinbase_transactions: usize,
    pub coinbase_blocks: usize,
    pub deepest_layer: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RootSpendCounts {
    pub spent: usize,
    pub unspent: usize,
    pub unknown: usize,
}

/// Distributions of the known coinbase transaction occurrences.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoinbaseDistribution {
    pub by_utc_year: BTreeMap<i32, usize>,
    pub unknown_year: usize,
    /// Counts keyed by the first block height of each mainnet subsidy epoch.
    pub by_epoch_start: BTreeMap<u32, usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoinbaseSummary {
    pub distribution: CoinbaseDistribution,
    /// Inclusive block-height bounds across all reached occurrences.
    pub block_heights: Option<(u32, u32)>,
    /// Earliest and latest reached occurrences with a known block timestamp.
    pub dated_origins: Option<(DatedCoinbase, DatedCoinbase)>,
}

/// Ordered by block timestamp, with block height as the tie-breaker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DatedCoinbase {
    pub block_time: u32,
    pub block_height: u32,
}

impl Ancestry {
    pub fn statistics(&self) -> GraphStatistics {
        let mut statistics = GraphStatistics {
            root_outputs: 0,
            root_spend_counts: RootSpendCounts::default(),
            received_sat: Some(0),
            unspent_sat: Some(0),
            outputs: self.nodes().len(),
            transactions: 0,
            addresses: 0,
            edges: 0,
            inspected: 0,
            pending: 0,
            unresolved: 0,
            open_inputs: 0,
            coinbase_outputs: 0,
            coinbase_transactions: 0,
            coinbase_blocks: 0,
            deepest_layer: None,
        };
        let mut transactions = HashSet::new();
        let mut addresses = HashSet::new();
        let mut coinbase_transactions = HashSet::new();
        let mut coinbase_blocks = HashSet::new();

        for node in self.nodes() {
            let output = &node.output;
            let transaction = output.id.transaction;
            transactions.insert(transaction);
            if let Some(address) = output.metadata.address() {
                addresses.insert(address);
            }
            if node.is_root {
                statistics.root_outputs += 1;
                match node.spend_status {
                    SpendStatus::Spent => statistics.root_spend_counts.spent += 1,
                    SpendStatus::Unspent => {
                        statistics.root_spend_counts.unspent += 1;
                        statistics.unspent_sat = statistics
                            .unspent_sat
                            .zip(output.metadata.value_sat)
                            .map(|(sum, value)| sum + u128::from(value));
                    }
                    SpendStatus::Unknown => statistics.root_spend_counts.unknown += 1,
                }
                statistics.received_sat = statistics
                    .received_sat
                    .zip(output.metadata.value_sat)
                    .map(|(sum, value)| sum + u128::from(value));
            }
            statistics.deepest_layer = statistics.deepest_layer.max(Some(node.layer));

            match &node.inspection {
                Inspection::Pending => statistics.pending += 1,
                Inspection::Coinbase => {
                    statistics.coinbase_outputs += 1;
                    coinbase_transactions.insert(transaction);
                    coinbase_blocks.insert(transaction.block_hash);
                }
                Inspection::Unavailable | Inspection::Inconsistent => statistics.unresolved += 1,
                Inspection::Inputs(inputs) => {
                    let open = inputs
                        .iter()
                        .filter(|input| input.predecessor.is_err())
                        .count();
                    statistics.edges += inputs.len() - open;
                    statistics.open_inputs += open;
                    if open == 0 {
                        statistics.inspected += 1;
                    } else {
                        statistics.unresolved += 1;
                    }
                }
            }
        }

        statistics.transactions = transactions.len();
        statistics.addresses = addresses.len();
        statistics.coinbase_transactions = coinbase_transactions.len();
        statistics.coinbase_blocks = coinbase_blocks.len();
        statistics
    }

    pub fn coinbase_distribution(&self) -> CoinbaseDistribution {
        self.coinbase_summary().distribution
    }

    pub fn coinbase_summary(&self) -> CoinbaseSummary {
        let mut transactions: HashMap<_, &Output> = HashMap::new();
        for node in self.nodes() {
            if node.inspection == Inspection::Coinbase {
                let output = &node.output;
                transactions
                    .entry(output.id.transaction)
                    .and_modify(|existing| {
                        if existing.metadata.block_time.is_none() {
                            *existing = output;
                        }
                    })
                    .or_insert(output);
            }
        }

        let mut summary = CoinbaseSummary::default();
        for output in transactions.values() {
            let height = output.block_height;
            include_in_range(&mut summary.block_heights, height);
            match output.metadata.block_time {
                Some(seconds) => {
                    include_in_range(
                        &mut summary.dated_origins,
                        DatedCoinbase {
                            block_time: seconds,
                            block_height: height,
                        },
                    );
                    let year = DateTime::from_timestamp(i64::from(seconds), 0)
                        .expect("every u32 Unix timestamp has a UTC date")
                        .year();
                    *summary.distribution.by_utc_year.entry(year).or_default() += 1;
                }
                None => summary.distribution.unknown_year += 1,
            }
            let epoch_start = height - height % SUBSIDY_HALVING_INTERVAL;
            *summary
                .distribution
                .by_epoch_start
                .entry(epoch_start)
                .or_default() += 1;
        }
        summary
    }
}

fn include_in_range<T: Copy + Ord>(range: &mut Option<(T, T)>, value: T) {
    *range = Some(range.map_or((value, value), |(min, max)| {
        (min.min(value), max.max(value))
    }));
}
