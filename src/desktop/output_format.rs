use bitcoin_genealogy_explorer::Output;
use chrono::{DateTime, Utc};

pub(super) const UNKNOWN: &str = "Nicht verfügbar";

pub(super) fn btc(value: u64) -> String {
    let fraction = value % 100_000_000;
    let whole = value / 100_000_000;
    if fraction == 0 {
        return format!("{whole} BTC");
    }
    let decimal = format!("{fraction:08}");
    format!("{whole},{} BTC", decimal.trim_end_matches('0'))
}

pub(super) fn block_time(output: &Output) -> Option<DateTime<Utc>> {
    output
        .metadata
        .block_time
        .and_then(|seconds| DateTime::from_timestamp(i64::from(seconds), 0))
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
            let prefix = hex::encode(&script.as_bytes()[..script.len().min(7)]);
            let suffix = if script.len() > 7 { "…" } else { "" };
            format!("Skript {prefix}{suffix}")
        }
        None => "Skript nicht verfügbar".to_owned(),
    }
}
