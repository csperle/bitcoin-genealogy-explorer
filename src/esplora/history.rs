use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    sync::atomic::AtomicBool,
};

use sha2::{Digest, Sha256};

use crate::{
    AddressHistory, AddressHistorySource, ChainCutoff, HistoricalTransaction,
    HistoryIssue as Issue, HistoryProgress,
    HistoryStatus::{CompleteAccordingToSource, Unverifiable},
    OutPoint, Output, OutputId, SpendStatus, has_ambiguous_mainnet_txid,
};

use super::{
    Esplora, Hash, ReadResult, Transport,
    client::Client,
    response::{Totals, Transaction, parse_hash},
};

const PAGE_SIZE: usize = 25;

impl<T: Transport> Client<'_, T> {
    fn read_history(
        &mut self,
        script: &[u8],
        history: &mut AddressHistory,
        report_progress: &mut dyn FnMut(HistoryProgress),
        scan: &mut Scan,
    ) -> ReadResult<()> {
        let cutoff = history.cutoff;
        let script_hash: Hash = Sha256::digest(script).into();

        let expected = self.totals(script_hash)?;
        let mut transactions = self.transaction_page(script_hash, None)?;
        // Totals bracket the newest page. Later chain growth cannot add entries
        // behind its cursor under the fixed-chain assumption.
        let first_page_totals = self.totals(script_hash)?;
        let mut verified_pages = 0;
        loop {
            let page = self.check_page(&transactions, script, cutoff, scan)?;
            self.check_cancelled()?;
            scan.record_page_spends(page.spends, page.incomplete_spend_data);
            history.outputs.extend(page.outputs);
            verified_pages += 1;
            report_progress(HistoryProgress {
                verified_pages,
                starting_outputs: history.outputs.len(),
            });
            self.check_cancelled()?;
            if page.ambiguous_cursor {
                return Err(Unverifiable(Issue::AmbiguousCursor));
            }
            let Some(next_cursor) = page.next_cursor else {
                break;
            };
            scan.cursors.insert(next_cursor);
            transactions = self.transaction_page(script_hash, Some(next_cursor))?;
        }

        if expected != first_page_totals || scan.totals != expected {
            return Err(Unverifiable(Issue::CoverageMismatch));
        }
        Ok(())
    }

    fn check_page(
        &mut self,
        transactions: &[Transaction],
        script: &[u8],
        cutoff: ChainCutoff,
        scan: &mut Scan,
    ) -> ReadResult<Page> {
        if transactions.len() > PAGE_SIZE {
            return Err(Unverifiable(Issue::InvalidResponse));
        }
        let mut page = Page::default();
        for transaction in transactions {
            self.check_cancelled()?;
            let txid = parse_hash(&transaction.txid)?;
            let (height, hash) = transaction.confirmed_block()?;
            if scan.last_block.is_some_and(|(last_height, last_hash)| {
                height > last_height || (height == last_height && hash != last_hash)
            }) || (height == cutoff.height && hash != cutoff.hash)
                || !scan.occurrences.insert((hash, txid))
            {
                return Err(Unverifiable(Issue::InconsistentHistory));
            }
            scan.last_block = Some((height, hash));
            if !scan.txids.insert(txid) {
                scan.duplicate_txids.insert(txid);
                page.ambiguous_cursor |= scan.cursors.contains(&txid);
            }

            let matches = transaction.matching_outputs(script)?;
            scan.totals.record(transaction, &matches)?;
            if height <= cutoff.height {
                for reference in transaction.spend_references(script) {
                    match reference {
                        Ok((previous, value)) => page.spends.push((
                            previous,
                            Spend {
                                height,
                                block: hash,
                                txid,
                                value,
                                position: None,
                            },
                        )),
                        Err(_) => page.incomplete_spend_data = true,
                    }
                }
            }
            if height <= cutoff.height && !matches.is_empty() {
                let position = self.transaction_position(hash, txid, scan)?;
                let coinbase = transaction.is_coinbase();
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
                    metadata: transaction.output_metadata(index, script),
                }));
            }
        }
        if transactions.len() == PAGE_SIZE {
            let txid = parse_hash(&transactions[PAGE_SIZE - 1].txid)?;
            page.ambiguous_cursor |= scan.duplicate_txids.contains(&txid);
            page.next_cursor = Some(txid);
        }
        Ok(page)
    }

    fn transaction_position(&mut self, hash: Hash, txid: Hash, scan: &mut Scan) -> ReadResult<u32> {
        let positions = match scan.positions.entry(hash) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(self.transaction_positions(hash)?),
        };
        positions
            .get(&txid)
            .copied()
            .ok_or(Unverifiable(Issue::InconsistentHistory))
    }
}

impl<T: Transport> AddressHistorySource for Esplora<T> {
    fn history(&mut self, script_pubkey: &[u8], cutoff: ChainCutoff) -> AddressHistory {
        self.history_cancellable(script_pubkey, cutoff, &AtomicBool::new(false), &mut |_| {})
    }

    fn history_cancellable(
        &mut self,
        script_pubkey: &[u8],
        cutoff: ChainCutoff,
        cancelled: &AtomicBool,
        report_progress: &mut dyn FnMut(HistoryProgress),
    ) -> AddressHistory {
        let mut history = AddressHistory {
            cutoff,
            outputs: Vec::new(),
            status: CompleteAccordingToSource,
        };
        let mut client = Client::new(&mut self.transport, cancelled);
        let mut scan = Scan::default();
        if let Err(status) =
            client.read_history(script_pubkey, &mut history, report_progress, &mut scan)
        {
            history.status = status;
        }
        for (previous, spend) in std::mem::take(&mut scan.pending_spends) {
            scan.record_spend(previous, spend);
        }
        for output in &mut history.outputs {
            output.metadata.history_spend_status = scan.spend_status(output, history.status);
        }
        history
    }
}

#[derive(Default)]
struct Scan {
    last_block: Option<(u32, Hash)>,
    occurrences: HashSet<(Hash, Hash)>,
    txids: HashSet<Hash>,
    duplicate_txids: HashSet<Hash>,
    cursors: HashSet<Hash>,
    positions: HashMap<Hash, HashMap<Hash, u32>>,
    totals: Totals,
    spends: HashMap<OutPoint, Option<Spend>>,
    pending_spends: Vec<(OutPoint, Spend)>,
    incomplete_spend_data: bool,
}

impl Scan {
    fn record_page_spends(&mut self, spends: Vec<(OutPoint, Spend)>, incomplete: bool) {
        self.incomplete_spend_data |= incomplete;
        let last_block = self.last_block.map(|(_, hash)| hash);
        let pending_block = self.pending_spends.first().map(|(_, spend)| spend.block);
        let pending = if pending_block != last_block
            || last_block.is_some_and(|block| self.positions.contains_key(&block))
        {
            std::mem::take(&mut self.pending_spends)
        } else {
            Vec::new()
        };
        for (previous, mut spend) in pending.into_iter().chain(spends) {
            if let Some(positions) = self.positions.get(&spend.block) {
                spend.position = positions.get(&spend.txid).copied();
            } else if Some(spend.block) == last_block {
                // A funding transaction from this block may appear on the next page.
                self.pending_spends.push((previous, spend));
                continue;
            }
            self.record_spend(previous, spend);
        }
        self.positions.retain(|hash, _| Some(*hash) == last_block);
    }

    fn record_spend(&mut self, previous: OutPoint, spend: Spend) {
        self.spends
            .entry(previous)
            .and_modify(|entry| *entry = None)
            .or_insert(Some(spend));
    }

    fn spend_status(&self, output: &Output, history_status: crate::HistoryStatus) -> SpendStatus {
        if self.duplicate_txids.contains(&output.txid)
            || has_ambiguous_mainnet_txid(output.coinbase, output.block_height)
        {
            return SpendStatus::Unknown;
        }
        let previous = OutPoint {
            txid: output.txid,
            index: output.id.index,
        };
        match self.spends.get(&previous) {
            Some(Some(spend))
                if spend.follows(output)
                    && spend.value.is_some()
                    && spend.value == output.metadata.value_sat =>
            {
                SpendStatus::Spent
            }
            None if history_status == CompleteAccordingToSource && !self.incomplete_spend_data => {
                SpendStatus::Unspent
            }
            _ => SpendStatus::Unknown,
        }
    }
}

struct Spend {
    height: u32,
    block: Hash,
    txid: Hash,
    value: Option<u64>,
    position: Option<u32>,
}

impl Spend {
    fn follows(&self, output: &Output) -> bool {
        if self.height == output.block_height {
            self.block == output.id.transaction.block_hash
                && self
                    .position
                    .is_some_and(|position| position > output.id.transaction.position)
        } else {
            self.height > output.block_height
        }
    }
}

#[derive(Default)]
struct Page {
    outputs: Vec<Output>,
    spends: Vec<(OutPoint, Spend)>,
    incomplete_spend_data: bool,
    next_cursor: Option<Hash>,
    ambiguous_cursor: bool,
}

impl Totals {
    fn record(&mut self, transaction: &Transaction, matching_outputs: &[u32]) -> ReadResult<()> {
        self.tx_count += 1;
        self.funded_txo_count += matching_outputs.len() as u64;
        for &index in matching_outputs {
            self.funded_txo_sum = self
                .funded_txo_sum
                .checked_add(transaction.output_value(index))
                .ok_or(Unverifiable(Issue::InvalidResponse))?;
        }
        Ok(())
    }
}
