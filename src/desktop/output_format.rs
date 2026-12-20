use bitcoin_genealogy_explorer::transaction_pattern::TransactionPatternKind;
use bitcoin_genealogy_explorer::{Node, Output, SpendStatus};
use chrono::{DateTime, Utc};

pub(super) const UNKNOWN: &str = "Nicht verfügbar";

pub(super) fn btc(value: impl Into<u128>) -> String {
    let value = value.into();
    let fraction = value % 100_000_000;
    let whole = number(value / 100_000_000);
    if fraction == 0 {
        return format!("{whole} BTC");
    }
    let decimal = format!("{fraction:08}");
    format!("{whole},{} BTC", decimal.trim_end_matches('0'))
}

pub(super) fn number(value: impl ToString) -> String {
    let digits = value.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('’');
        }
        grouped.push(digit);
    }
    grouped
}

pub(super) fn quantity(value: usize, singular: &str, plural: &str) -> String {
    format!(
        "{} {}",
        number(value),
        if value == 1 { singular } else { plural }
    )
}

pub(super) fn short_txid(txid: [u8; 32]) -> String {
    format!("{}…{}", hex::encode(&txid[..2]), hex::encode(&txid[30..]))
}

pub(super) fn spend_status_label(status: SpendStatus) -> &'static str {
    match status {
        SpendStatus::Spent => "spent",
        SpendStatus::Unspent => "unspent",
        SpendStatus::Unknown => "unbekannt",
    }
}

pub(super) fn node_role(node: &Node, shared: bool) -> String {
    [
        node.is_root.then_some("Ausgangs-Output"),
        node.output.coinbase.then_some("Coinbase"),
        shared.then_some("Gemeinsamer Vorfahr"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

pub(super) fn block_time(output: &Output) -> Option<DateTime<Utc>> {
    output
        .metadata
        .block_time
        .and_then(|seconds| DateTime::from_timestamp(i64::from(seconds), 0))
}

pub(super) fn age_at(time: DateTime<Utc>, reference: DateTime<Utc>) -> String {
    let seconds = reference.signed_duration_since(time).num_seconds();
    let elapsed = seconds.unsigned_abs();
    let days = number(elapsed / 86_400);
    let hours = elapsed / 3_600 % 24;
    let minutes = elapsed / 60 % 60;
    if seconds < 0 {
        format!("{days} d {hours} h {minutes} min nach Analysestart")
    } else {
        format!("{days} d {hours} h {minutes} min")
    }
}

pub(super) fn short_identity(output: &Output) -> String {
    if let Some(address) = output.metadata.address() {
        let address = address.to_string();
        if address.len() <= 16 {
            return address;
        }
        return format!("{}…{}", &address[..8], &address[address.len() - 6..]);
    }
    match &output.metadata.script_pubkey {
        Some(script) if script.is_empty() => "Leeres Skript".to_owned(),
        Some(script) => {
            let prefix = hex::encode(&script.as_bytes()[..script.len().min(5)]);
            let suffix = if script.len() > 5 { "…" } else { "" };
            format!("Skript {prefix}{suffix}")
        }
        None => "Skript unbekannt".to_owned(),
    }
}

pub(super) fn pattern_label(kind: TransactionPatternKind) -> &'static str {
    use TransactionPatternKind::*;
    match kind {
        SingleTransfer => "Einzeltransfer",
        StandardPayment => "Standardzahlung",
        MultiplePayment => "Mehrfachzahlung",
        BatchPayment => "Sammelzahlung",
        SmallConsolidation => "Kleine Konsolidierung",
        Consolidation => "Konsolidierung",
        ManyInputPayment => "Zahlung mit vielen Inputs",
        Complex => "Komplexe Transaktion",
        EqualAmounts => "Betragsgleiche Outputs",
        Split => "Aufteilung",
        DataOutput => "Datenausgabe",
    }
}
