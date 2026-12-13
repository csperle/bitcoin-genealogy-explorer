//! Esplora address-history adapter with an injectable HTTP transport.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{
    AddressHistory, AddressHistorySource, ChainCutoff, HistoricalTransaction, HistoryIssue,
    HistoryStatus, Output, OutputId,
};

use HistoryIssue as Issue;
use HistoryStatus::{CompleteAccordingToSource, Interrupted, Superseded, Unverifiable};

type Hash = [u8; 32];
type ReadResult<T> = Result<T, HistoryStatus>;
const PAGE_SIZE: usize = 25;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportError {
    Unavailable,
    HttpStatus(u16),
}

/// Reads a successful Esplora response body from a path relative to the Mainnet API base.
/// An implementation must report unsuccessful HTTP status codes as errors.
pub trait Transport {
    fn get(&mut self, path: &str) -> Result<Vec<u8>, TransportError>;
}

pub struct Esplora<T> {
    transport: T,
}

impl<T: Transport> Esplora<T> {
    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    fn get(&mut self, path: &str) -> ReadResult<Vec<u8>> {
        self.transport.get(path).map_err(|error| match error {
            TransportError::Unavailable => Interrupted(Issue::Unavailable),
            TransportError::HttpStatus(code @ (408 | 429 | 500..=599)) => {
                Interrupted(Issue::HttpStatus(code))
            }
            TransportError::HttpStatus(code) => Unverifiable(Issue::HttpStatus(code)),
        })
    }

    fn json<R: serde::de::DeserializeOwned>(&mut self, path: &str) -> ReadResult<R> {
        serde_json::from_slice(&self.get(path)?).map_err(|_| Unverifiable(Issue::InvalidResponse))
    }

    fn text_hash(&mut self, path: &str) -> ReadResult<Hash> {
        let body = self.get(path)?;
        let text = std::str::from_utf8(&body).map_err(|_| Unverifiable(Issue::InvalidResponse))?;
        parse_hash(text.trim())
    }

    fn hash_at(&mut self, height: u32) -> ReadResult<Hash> {
        self.text_hash(&format!("/block-height/{height}"))
    }

    fn check_cutoff(&mut self, cutoff: ChainCutoff) -> ReadResult<()> {
        match self.hash_at(cutoff.height) {
            Ok(hash) if hash == cutoff.hash => Ok(()),
            Ok(_) => Err(Superseded),
            // The active chain may have dropped below the cutoff height.
            Err(Unverifiable(Issue::HttpStatus(404))) => {
                if self.is_active(cutoff.hash)? {
                    Err(Unverifiable(Issue::InconsistentHistory))
                } else {
                    Err(Superseded)
                }
            }
            Err(status) => Err(status),
        }
    }

    fn is_active(&mut self, hash: Hash) -> ReadResult<bool> {
        let status: BlockStatus = self.json(&format!("/block/{}/status", hex::encode(hash)))?;
        Ok(status.in_best_chain)
    }

    fn totals(&mut self, path: &str, script_hash: Hash) -> ReadResult<Totals> {
        let stats: ScriptStats = self.json(path)?;
        if parse_hash(&stats.scripthash)? != script_hash {
            return Err(Unverifiable(Issue::InconsistentHistory));
        }
        Ok(stats.chain_stats)
    }

    fn read_history(&mut self, script: &[u8], history: &mut AddressHistory) -> ReadResult<()> {
        let cutoff = history.cutoff;
        self.check_cutoff(cutoff)?;
        let script_hash: Hash = Sha256::digest(script).into();
        let stats_path = format!("/scripthash/{}", hex::encode(script_hash));
        let pages_path = format!("{stats_path}/txs/chain");
        let mut scan = Scan::default();

        let initial = (|| {
            let tip = self.text_hash("/blocks/tip/hash")?;
            Ok((tip, self.totals(&stats_path, script_hash)?))
        })();
        self.check_cutoff(cutoff)?;
        let (tip, expected) = initial?;
        let mut cursor = None;
        loop {
            let path = match cursor {
                Some(txid) => format!("{pages_path}/{}", hex::encode(txid)),
                None => pages_path.clone(),
            };
            let page = self.read_page(&path, script, cutoff, &mut scan);
            // Do not publish a page read while the cutoff was being replaced.
            self.check_cutoff(cutoff)?;
            let page = page?;
            history.outputs.extend(page.outputs);
            if page.ambiguous_cursor {
                return Err(Unverifiable(Issue::AmbiguousCursor));
            }
            let Some(next_cursor) = page.next_cursor else {
                break;
            };
            scan.cursors.insert(next_cursor);
            cursor = Some(next_cursor);
        }

        let end = (|| {
            let totals = self.totals(&stats_path, script_hash)?;
            Ok((totals, self.is_active(tip)?))
        })();
        self.check_cutoff(cutoff)?;
        let (final_totals, initial_tip_active) = end?;
        if !initial_tip_active {
            return Err(Unverifiable(Issue::ChainChangedAboveCutoff));
        }
        if expected != final_totals || scan.totals != final_totals {
            return Err(Unverifiable(Issue::CoverageMismatch));
        }
        Ok(())
    }

    fn read_page(
        &mut self,
        path: &str,
        script: &[u8],
        cutoff: ChainCutoff,
        scan: &mut Scan,
    ) -> ReadResult<Page> {
        let transactions: Vec<Transaction> = self.json(path)?;
        if transactions.len() > PAGE_SIZE {
            return Err(Unverifiable(Issue::InvalidResponse));
        }
        let mut page = Page::default();
        let mut blocks = BTreeMap::new();
        for transaction in &transactions {
            let txid = parse_hash(&transaction.txid)?;
            let (height, hash) = transaction.status.confirmed_block()?;
            if scan.last_height.is_some_and(|last| height > last)
                || !scan.occurrences.insert((hash, txid))
                || blocks
                    .insert(height, hash)
                    .is_some_and(|other| other != hash)
            {
                return Err(Unverifiable(Issue::InconsistentHistory));
            }
            scan.last_height = Some(height);
            if !scan.txids.insert(txid) {
                scan.duplicate_txids.insert(txid);
                page.ambiguous_cursor |= scan.cursors.contains(&txid);
            }

            let matches = transaction.matching_outputs(script)?;
            scan.totals.record(transaction, &matches)?;
            if height <= cutoff.height && !matches.is_empty() {
                let position = self.transaction_position(hash, txid, scan)?;
                let coinbase = transaction.vin[0].is_coinbase;
                if coinbase != (position == 0) {
                    return Err(Unverifiable(Issue::InconsistentHistory));
                }
                page.outputs.extend(matches.into_iter().map(|index| Output {
                    id: OutputId {
                        transaction: HistoricalTransaction {
                            block_hash: hash,
                            position,
                        },
                        index,
                    },
                    txid,
                    block_height: height,
                    coinbase,
                }));
            }
        }
        for (&height, &hash) in &blocks {
            if self.hash_at(height)? != hash {
                return Err(Unverifiable(Issue::InconsistentHistory));
            }
        }
        if transactions.len() == PAGE_SIZE {
            let txid = parse_hash(&transactions[PAGE_SIZE - 1].txid)?;
            page.ambiguous_cursor |= scan.duplicate_txids.contains(&txid);
            page.next_cursor = Some(txid);
            // Only the oldest block on this page can continue on the next one.
            let last_block = blocks.first_key_value().map(|(_, hash)| hash);
            scan.positions.retain(|hash, _| Some(hash) == last_block);
        }
        Ok(page)
    }

    fn transaction_position(&mut self, hash: Hash, txid: Hash, scan: &mut Scan) -> ReadResult<u32> {
        use std::collections::hash_map::Entry;

        let positions = match scan.positions.entry(hash) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let txids: Vec<String> =
                    self.json(&format!("/block/{}/txids", hex::encode(hash)))?;
                let mut positions = HashMap::new();
                for (index, id) in txids.iter().enumerate() {
                    let index =
                        u32::try_from(index).map_err(|_| Unverifiable(Issue::InvalidResponse))?;
                    if positions.insert(parse_hash(id)?, index).is_some() {
                        return Err(Unverifiable(Issue::InconsistentHistory));
                    }
                }
                entry.insert(positions)
            }
        };
        positions
            .get(&txid)
            .copied()
            .ok_or(Unverifiable(Issue::InconsistentHistory))
    }
}

impl<T: Transport> AddressHistorySource for Esplora<T> {
    fn history(&mut self, script_pubkey: &[u8], cutoff: ChainCutoff) -> AddressHistory {
        let mut history = AddressHistory {
            cutoff,
            outputs: Vec::new(),
            status: CompleteAccordingToSource,
        };
        if let Err(status) = self.read_history(script_pubkey, &mut history) {
            history.status = status;
        }
        history
    }
}

#[derive(Default)]
struct Scan {
    last_height: Option<u32>,
    occurrences: HashSet<(Hash, Hash)>,
    txids: HashSet<Hash>,
    duplicate_txids: HashSet<Hash>,
    cursors: HashSet<Hash>,
    positions: HashMap<Hash, HashMap<Hash, u32>>,
    totals: Totals,
}

#[derive(Default)]
struct Page {
    outputs: Vec<Output>,
    next_cursor: Option<Hash>,
    ambiguous_cursor: bool,
}

#[derive(Deserialize)]
struct ScriptStats {
    scripthash: String,
    chain_stats: Totals,
}

#[derive(Default, Deserialize, PartialEq, Eq)]
struct Totals {
    tx_count: u64,
    funded_txo_count: u64,
    funded_txo_sum: u64,
}

impl Totals {
    fn record(&mut self, transaction: &Transaction, matching_outputs: &[u32]) -> ReadResult<()> {
        self.tx_count += 1;
        self.funded_txo_count += matching_outputs.len() as u64;
        for &index in matching_outputs {
            self.funded_txo_sum = self
                .funded_txo_sum
                .checked_add(transaction.vout[index as usize].value)
                .ok_or(Unverifiable(Issue::InvalidResponse))?;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct BlockStatus {
    in_best_chain: bool,
}

#[derive(Deserialize)]
struct Transaction {
    txid: String,
    vin: Vec<TxInput>,
    vout: Vec<TxOutput>,
    status: TransactionStatus,
}

impl Transaction {
    fn matching_outputs(&self, script: &[u8]) -> ReadResult<Vec<u32>> {
        if self.vin.is_empty()
            || self.vout.is_empty()
            || (self.vin.len() != 1 && self.vin.iter().any(|input| input.is_coinbase))
        {
            return Err(Unverifiable(Issue::InvalidResponse));
        }
        let mut matches = Vec::new();
        for (index, output) in self.vout.iter().enumerate() {
            if output.pays_to(script)? {
                matches
                    .push(u32::try_from(index).map_err(|_| Unverifiable(Issue::InvalidResponse))?);
            }
        }
        if matches.is_empty() {
            for previous in self.vin.iter().filter_map(|input| input.prevout.as_ref()) {
                if previous.pays_to(script)? {
                    return Ok(matches);
                }
            }
            return Err(Unverifiable(Issue::InconsistentHistory));
        }
        Ok(matches)
    }
}

#[derive(Deserialize)]
struct TxInput {
    is_coinbase: bool,
    prevout: Option<TxOutput>,
}

#[derive(Deserialize)]
struct TxOutput {
    scriptpubkey: String,
    value: u64,
}

impl TxOutput {
    fn pays_to(&self, script: &[u8]) -> ReadResult<bool> {
        let bytes =
            hex::decode(&self.scriptpubkey).map_err(|_| Unverifiable(Issue::InvalidResponse))?;
        Ok(bytes == script)
    }
}

#[derive(Deserialize)]
struct TransactionStatus {
    confirmed: bool,
    block_height: Option<u32>,
    block_hash: Option<String>,
}

impl TransactionStatus {
    fn confirmed_block(&self) -> ReadResult<(u32, Hash)> {
        if let (true, Some(height), Some(hash)) =
            (self.confirmed, self.block_height, &self.block_hash)
        {
            return Ok((height, parse_hash(hash)?));
        }
        Err(Unverifiable(Issue::InconsistentHistory))
    }
}

fn parse_hash(text: &str) -> ReadResult<Hash> {
    let mut hash = [0; 32];
    hex::decode_to_slice(text, &mut hash).map_err(|_| Unverifiable(Issue::InvalidResponse))?;
    Ok(hash)
}
