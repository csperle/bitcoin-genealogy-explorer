use std::{
    collections::{BTreeMap, HashMap, HashSet, hash_map::Entry},
    sync::atomic::AtomicBool,
};

use sha2::{Digest, Sha256};

use crate::{
    AddressHistory, AddressHistorySource, ChainCutoff, HistoricalTransaction,
    HistoryIssue as Issue, HistoryProgress,
    HistoryStatus::{CompleteAccordingToSource, Superseded, Unverifiable},
    Output, OutputId,
};

use super::{
    Esplora, Hash, ReadResult, Transport,
    client::Client,
    response::{Totals, Transaction, parse_hash},
};

const PAGE_SIZE: usize = 25;

impl<T: Transport> Client<'_, T> {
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

    fn read_history(
        &mut self,
        script: &[u8],
        history: &mut AddressHistory,
        report_progress: &mut dyn FnMut(HistoryProgress),
    ) -> ReadResult<()> {
        let cutoff = history.cutoff;
        self.check_cutoff(cutoff)?;
        let script_hash: Hash = Sha256::digest(script).into();
        let mut scan = Scan::default();

        let initial = (|| {
            let tip = self.tip()?;
            Ok((tip, self.totals(script_hash)?))
        })();
        self.check_cutoff(cutoff)?;
        let (tip, expected) = initial?;
        let mut cursor = None;
        let mut verified_pages = 0;
        loop {
            let page = self
                .transaction_page(script_hash, cursor)
                .and_then(|transactions| self.check_page(&transactions, script, cutoff, &mut scan));
            // Do not publish a page read while the cutoff was being replaced.
            self.check_cutoff(cutoff)?;
            let page = page?;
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
            cursor = Some(next_cursor);
        }

        let end = (|| {
            let totals = self.totals(script_hash)?;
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
        let mut blocks = BTreeMap::new();
        for transaction in transactions {
            self.check_cancelled()?;
            let txid = parse_hash(&transaction.txid)?;
            let (height, hash) = transaction.confirmed_block()?;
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
        if let Err(status) = client.read_history(script_pubkey, &mut history, report_progress) {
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
