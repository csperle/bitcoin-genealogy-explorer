//! Electrum protocol access.

mod history;
mod inputs;
mod rpc;
mod transactions;

use crate::{
    AddressHistory, ChainCutoff, HistoryError, HistoryIssue, HistoryProgress, Source,
    esplora::HttpTransport,
};
use serde_json::{Value, json};
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) use inputs::Inputs;
pub(crate) use rpc::Rpc;

type Result<T> = std::result::Result<T, HistoryError>;
const UNAVAILABLE: HistoryError = HistoryError::Interrupted(HistoryIssue::Unavailable);
const INVALID: HistoryError = HistoryError::Unverifiable(HistoryIssue::InvalidResponse);
const INCONSISTENT: HistoryError = HistoryError::Unverifiable(HistoryIssue::InconsistentHistory);
