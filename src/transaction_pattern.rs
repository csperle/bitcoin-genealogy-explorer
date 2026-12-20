//! Deterministic observations about a complete generating transaction.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use bitcoin::TxOut;

const SMALL_CONSOLIDATION_INPUTS: usize = 4;
const MANY_INPUTS: usize = 6;
const CONSOLIDATION_INPUTS: usize = 10;
const BATCH_OUTPUTS: usize = 10;
const BATCH_OUTPUTS_PER_INPUT: usize = 3;
const EQUAL_INPUTS: usize = 5;
const EQUAL_SCRIPTS: usize = 5;
const EQUAL_PERCENT: usize = 30;
const SPLIT_OUTPUTS: usize = 5;
const SPLIT_PERCENT: usize = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AmountGroup {
    pub value_sat: u64,
    pub output_count: usize,
    pub distinct_scripts: usize,
}

impl AmountGroup {
    fn rank(&self) -> (usize, usize, Reverse<u64>) {
        (
            self.output_count,
            self.distinct_scripts,
            Reverse(self.value_sat),
        )
    }

    fn covers(&self, percent: usize, total: usize) -> bool {
        self.output_count as u128 * 100 >= total as u128 * percent as u128
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransactionFeatures {
    pub input_count: usize,
    pub output_count: usize,
    pub op_return_count: usize,
    pub relevant_output_count: usize,
    pub distinct_scripts: usize,
    pub distinct_amounts: usize,
    pub largest_group: Option<AmountGroup>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransactionPattern {
    pub features: TransactionFeatures,
    pub kind: TransactionPatternKind,
    /// The group that triggered EqualAmounts or Split, which may be smaller than the largest group.
    pub matching_group: Option<AmountGroup>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionPatternKind {
    SingleTransfer,
    StandardPayment,
    MultiplePayment,
    BatchPayment,
    SmallConsolidation,
    Consolidation,
    ManyInputPayment,
    Complex,
    EqualAmounts,
    Split,
    DataOutput,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionInterpretation {
    FullTransfer,
    ExactPayment,
    WalletTransfer,
    PaymentWithoutChange,
    PaymentWithChange,
    MultipleRecipients,
    ExchangePayout,
    MiningPoolPayout,
    OtherBatchPayment,
    CombiningSmallBalances,
    CombiningDeposits,
    PaymentFromSmallBalances,
    ConsolidationAndBatchPayment,
    CollaborativeTransaction,
    CoinJoin,
    EqualBatchPayment,
    BalanceSplit,
    SimilarPayments,
    DataAnchoring,
    ProtocolInformation,
}

impl TransactionPatternKind {
    pub fn interpretations(self) -> &'static [TransactionInterpretation] {
        use TransactionInterpretation::*;
        match self {
            Self::SingleTransfer => &[FullTransfer, ExactPayment, WalletTransfer],
            Self::StandardPayment => &[PaymentWithChange],
            Self::MultiplePayment => &[MultipleRecipients],
            Self::BatchPayment => &[ExchangePayout, MiningPoolPayout, OtherBatchPayment],
            Self::SmallConsolidation => &[CombiningSmallBalances, PaymentWithoutChange],
            Self::Consolidation => &[CombiningSmallBalances, CombiningDeposits],
            Self::ManyInputPayment => &[PaymentFromSmallBalances],
            Self::Complex => &[ConsolidationAndBatchPayment, CollaborativeTransaction],
            Self::EqualAmounts => &[CoinJoin, EqualBatchPayment, BalanceSplit],
            Self::Split => &[BalanceSplit, SimilarPayments],
            Self::DataOutput => &[DataAnchoring, ProtocolInformation],
        }
    }
}

impl TransactionPattern {
    pub fn visible_kind(&self) -> Option<TransactionPatternKind> {
        use TransactionPatternKind::*;
        match self.kind {
            SingleTransfer | StandardPayment => {
                (self.features.op_return_count > 0).then_some(DataOutput)
            }
            kind => Some(kind),
        }
    }

    /// Prefer the data observation over a hidden ordinary payment or transfer.
    pub fn interpretations(&self) -> &'static [TransactionInterpretation] {
        self.visible_kind().unwrap_or(self.kind).interpretations()
    }
}

/// Supply all outputs and count unresolved inputs too. If any required data is
/// unavailable, skip classification instead of passing a partial transaction.
/// Coinbase already has its own marker.
pub fn classify(
    coinbase: bool,
    input_count: usize,
    outputs: &[TxOut],
) -> Option<TransactionPattern> {
    if coinbase || input_count == 0 || outputs.is_empty() {
        return None;
    }

    let mut scripts = HashSet::new();
    let mut amount_scripts = HashSet::new();
    let mut groups = HashMap::new();
    let mut op_return_count = 0;
    let mut relevant_output_count = 0;
    for output in outputs {
        let script = output.script_pubkey.as_script();
        let value_sat = output.value.to_sat();
        if script.is_op_return() {
            op_return_count += 1;
        } else if value_sat > 0 {
            relevant_output_count += 1;
            scripts.insert(script);
            let group = groups.entry(value_sat).or_insert(AmountGroup {
                value_sat,
                output_count: 0,
                distinct_scripts: 0,
            });
            group.output_count += 1;
            if amount_scripts.insert((value_sat, script)) {
                group.distinct_scripts += 1;
            }
        }
    }
    let features = TransactionFeatures {
        input_count,
        output_count: outputs.len(),
        op_return_count,
        relevant_output_count,
        distinct_scripts: scripts.len(),
        distinct_amounts: groups.len(),
        largest_group: groups.values().max_by_key(|group| group.rank()).copied(),
    };
    let (kind, matching_group) = features.pattern(groups.into_values())?;
    Some(TransactionPattern {
        features,
        kind,
        matching_group,
    })
}

impl TransactionFeatures {
    fn pattern(
        &self,
        groups: impl Iterator<Item = AmountGroup>,
    ) -> Option<(TransactionPatternKind, Option<AmountGroup>)> {
        use TransactionPatternKind::*;
        let inputs = self.input_count;
        let outputs = self.relevant_output_count;
        if outputs == 0 {
            return (self.op_return_count > 0).then_some((DataOutput, None));
        }

        if inputs >= EQUAL_INPUTS
            && let Some(group) = groups
                .filter(|group| {
                    group.distinct_scripts >= EQUAL_SCRIPTS && group.covers(EQUAL_PERCENT, outputs)
                })
                .max_by_key(AmountGroup::rank)
        {
            return Some((EqualAmounts, Some(group)));
        }
        if inputs < MANY_INPUTS
            && outputs >= SPLIT_OUTPUTS
            && let Some(group) = self
                .largest_group
                .filter(|group| group.covers(SPLIT_PERCENT, outputs))
        {
            return Some((Split, Some(group)));
        }

        let many_inputs = inputs >= MANY_INPUTS;
        if outputs >= BATCH_OUTPUTS && (!many_inputs || outputs / inputs >= BATCH_OUTPUTS_PER_INPUT)
        {
            return Some((BatchPayment, None));
        }
        let kind = match (many_inputs, outputs) {
            (_, 1) if inputs >= CONSOLIDATION_INPUTS => Consolidation,
            (_, 1) if inputs >= SMALL_CONSOLIDATION_INPUTS => SmallConsolidation,
            (_, 1) => SingleTransfer,
            (false, 2) => StandardPayment,
            (false, _) => MultiplePayment,
            (true, 2) => ManyInputPayment,
            (true, _) => Complex,
        };
        Some((kind, None))
    }
}
