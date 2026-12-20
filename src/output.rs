use std::sync::Arc;

use bitcoin::{Address, Network, ScriptBuf};

use crate::{ancestry::OutputId, transaction_pattern::TransactionPattern};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub id: OutputId,
    pub txid: [u8; 32],
    pub block_height: u32,
    pub coinbase: bool,
    pub metadata: OutputMetadata,
}

/// Identifies the coinbase occurrences whose TXIDs were reused on Bitcoin Mainnet.
pub fn has_ambiguous_mainnet_txid(coinbase: bool, block_height: u32) -> bool {
    coinbase && matches!(block_height, 91_722 | 91_812 | 91_842 | 91_880)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpendStatus {
    #[default]
    Unknown,
    Spent,
    Unspent,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutputMetadata {
    pub value_sat: Option<u64>,
    pub script_pubkey: Option<ScriptBuf>,
    /// Unix timestamp in seconds from the confirming block header.
    pub block_time: Option<u32>,
    pub input_count: Option<usize>,
    pub output_count: Option<usize>,
    /// Shared by outputs of the same historical transaction.
    pub transaction_pattern: Option<Arc<TransactionPattern>>,
    /// Spend status established by the address history at the analysis cutoff.
    pub history_spend_status: SpendStatus,
}

impl OutputMetadata {
    pub fn address(&self) -> Option<Address> {
        Address::from_script(self.script_pubkey.as_deref()?, Network::Bitcoin).ok()
    }

    pub fn script_type(&self) -> Option<&'static str> {
        let script = self.script_pubkey.as_deref()?;
        Some(if script.is_p2pkh() {
            "P2PKH"
        } else if script.is_p2sh() {
            "P2SH"
        } else if script.is_p2wpkh() {
            "P2WPKH"
        } else if script.is_p2wsh() {
            "P2WSH"
        } else if script.is_p2tr() {
            "P2TR"
        } else if script.is_p2pk() {
            "P2PK"
        } else if script.is_multisig() {
            "Multisig"
        } else if script.is_op_return() {
            "OP_RETURN"
        } else if script.is_witness_program() {
            "Unbekanntes Witness-Programm"
        } else {
            "Nichtstandard"
        })
    }

    pub(crate) fn fill_missing(&mut self, other: Self) {
        self.value_sat = self.value_sat.or(other.value_sat);
        self.script_pubkey = self.script_pubkey.take().or(other.script_pubkey);
        self.block_time = self.block_time.or(other.block_time);
        self.input_count = self.input_count.or(other.input_count);
        self.output_count = self.output_count.or(other.output_count);
        if self.transaction_pattern.is_none() {
            self.transaction_pattern = other.transaction_pattern;
        }
    }
}
