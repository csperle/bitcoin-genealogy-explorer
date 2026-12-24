use std::{
    collections::{HashMap, HashSet},
    sync::atomic::{AtomicBool, Ordering},
};

use sha2::{Digest, Sha256};

use crate::{
    AddressHistory, AddressHistorySource, BlockListProgress, ChainCutoff, HistoricalTransaction,
    HistoryError::{Interrupted, Unverifiable},
    HistoryIssue as Issue, HistoryProgress,
    HistoryStatus::CompleteAccordingToSource,
    OutPoint, Output, OutputId, OutputMetadata, SpendStatus, has_ambiguous_mainnet_txid,
};

use super::{
    Esplora, Hash, ReadResult, Transport,
    client::{Client, parse_positions, positions_path},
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
        let mut pages = Vec::new();
        let coverage = self.collect_pages(script, history.cutoff, scan, &mut pages);
        self.check_cancelled()?;
        if matches!(
            coverage,
            Err(Interrupted(Issue::Cancelled | Issue::HttpStatus(429 | 503)))
        ) {
            return coverage;
        }

        let mut blocks = HashSet::new();
        for page in &pages {
            self.check_cancelled()?;
            blocks.extend(page.funding.iter().map(|transaction| transaction.block));
        }
        let mut block_lists = BlockListProgress {
            loaded: 0,
            total: blocks.len(),
        };
        let mut progress = HistoryProgress {
            verified_pages: 0,
            starting_outputs: 0,
            block_lists: (block_lists.total > 0).then_some(block_lists),
        };
        if progress.block_lists.is_some() {
            report_progress(progress);
        }

        for page in pages {
            self.check_cancelled()?;
            let mut seen = HashSet::new();
            let blocks: Vec<_> = page
                .funding
                .iter()
                .map(|funding| funding.block)
                .filter(|block| !scan.positions.contains_key(block) && seen.insert(*block))
                .collect();
            let paths: Vec<_> = blocks.iter().copied().map(positions_path).collect();
            let mut funding = page.funding.into_iter().peekable();
            let cancelled = self.cancelled;
            let mut publish = |positions: &HashMap<Hash, HashMap<Hash, u32>>,
                               progress: &mut HistoryProgress| {
                while let Some(list) = funding.peek().and_then(|item| positions.get(&item.block)) {
                    if cancelled.load(Ordering::Relaxed) {
                        return Err(Interrupted(Issue::Cancelled));
                    }
                    let item = funding.next().expect("funding transaction");
                    history.outputs.extend(item.into_outputs(list)?);
                    progress.starting_outputs = history.outputs.len();
                    report_progress(*progress);
                }
                Ok(())
            };
            publish(&scan.positions, &mut progress)?;
            let mut result = Ok(());
            let mut blocks = blocks.into_iter();
            self.get_many(&paths, |body| {
                result = (|| {
                    let positions = parse_positions(&body?)?;
                    scan.positions
                        .insert(blocks.next().expect("requested block"), positions);
                    block_lists.loaded += 1;
                    progress.block_lists = Some(block_lists);
                    publish(&scan.positions, &mut progress)
                })();
                result.is_ok()
            })?;
            result?;
            scan.record_page_spends(page.last_block, page.spends, page.incomplete_spend_data);
            progress.verified_pages += 1;
            report_progress(progress);
        }
        self.check_cancelled()?;
        coverage
    }

    fn collect_pages(
        &mut self,
        script: &[u8],
        cutoff: ChainCutoff,
        scan: &mut Scan,
        pages: &mut Vec<Page>,
    ) -> ReadResult<()> {
        let script_hash: Hash = Sha256::digest(script).into();
        let expected = self.totals(script_hash)?;
        let mut transactions = self.transaction_page(script_hash, None)?;
        // Totals bracket the newest page. Later chain growth cannot add entries
        // behind its cursor under the fixed-chain assumption.
        let first_page_totals = self.totals(script_hash)?;
        loop {
            let page = self.prepare_page(&transactions, script, cutoff, scan)?;
            let next_cursor = page.next_cursor;
            let ambiguous_cursor = page.ambiguous_cursor;
            pages.push(page);
            if ambiguous_cursor {
                return Err(Unverifiable(Issue::AmbiguousCursor));
            }
            let Some(next_cursor) = next_cursor else {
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

    fn prepare_page(
        &self,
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
                || *scan.block_heights.entry(hash).or_insert(height) != height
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
                let pattern = transaction.pattern();
                page.funding.push(FundingTransaction {
                    block: hash,
                    txid,
                    height,
                    coinbase: transaction.is_coinbase(),
                    outputs: matches
                        .into_iter()
                        .map(|index| {
                            (
                                index,
                                transaction.output_metadata(index, script, pattern.clone()),
                            )
                        })
                        .collect(),
                });
            }
        }
        page.last_block = scan.last_block.map(|(_, hash)| hash);
        if transactions.len() == PAGE_SIZE {
            let txid = parse_hash(&transactions[PAGE_SIZE - 1].txid)?;
            page.ambiguous_cursor |= scan.duplicate_txids.contains(&txid);
            page.next_cursor = Some(txid);
        }
        Ok(page)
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
        if let Err(error) =
            client.read_history(script_pubkey, &mut history, report_progress, &mut scan)
        {
            history.status = error.into();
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
    block_heights: HashMap<Hash, u32>,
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
    fn record_page_spends(
        &mut self,
        last_block: Option<Hash>,
        spends: Vec<(OutPoint, Spend)>,
        incomplete: bool,
    ) {
        self.incomplete_spend_data |= incomplete;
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
    funding: Vec<FundingTransaction>,
    spends: Vec<(OutPoint, Spend)>,
    incomplete_spend_data: bool,
    next_cursor: Option<Hash>,
    ambiguous_cursor: bool,
    last_block: Option<Hash>,
}

struct FundingTransaction {
    block: Hash,
    txid: Hash,
    height: u32,
    coinbase: bool,
    outputs: Vec<(u32, OutputMetadata)>,
}

impl FundingTransaction {
    fn into_outputs(
        self,
        positions: &HashMap<Hash, u32>,
    ) -> ReadResult<impl Iterator<Item = Output>> {
        let position = positions
            .get(&self.txid)
            .copied()
            .filter(|&position| self.coinbase == (position == 0))
            .ok_or(Unverifiable(Issue::InconsistentHistory))?;
        let transaction = HistoricalTransaction {
            block_hash: self.block,
            position,
        };
        Ok(self
            .outputs
            .into_iter()
            .map(move |(index, metadata)| Output {
                id: OutputId { transaction, index },
                txid: self.txid,
                block_height: self.height,
                coinbase: self.coinbase,
                metadata,
            }))
    }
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
