use bitcoin_genealogy_explorer::transaction_pattern::{
    TransactionInterpretation, TransactionPattern, TransactionPatternKind,
};
use eframe::egui;

use super::output_format::{btc, pattern_label, quantity};

pub(super) fn show(ui: &mut egui::Ui, pattern: &TransactionPattern) {
    let visible_kind = pattern.visible_kind();
    let kind = visible_kind.unwrap_or(pattern.kind);
    let features = &pattern.features;
    ui.strong(pattern_label(kind));
    let inputs = quantity(features.input_count, "Input", "Inputs");
    let outputs = quantity(features.output_count, "Output", "Outputs");
    if features.relevant_output_count == features.output_count {
        ui.monospace(format!("{inputs} → {outputs}"));
    } else {
        ui.monospace(format!("{inputs} → {outputs} insgesamt"));
        ui.label(quantity(
            features.relevant_output_count,
            "relevanter Output",
            "relevante Outputs",
        ));
    }
    if features.op_return_count > 0 {
        let count = quantity(
            features.op_return_count,
            "OP_RETURN-Output",
            "OP_RETURN-Outputs",
        );
        if kind == TransactionPatternKind::DataOutput {
            ui.label(count);
        } else {
            ui.label(format!("Datenausgabe · {count}"));
        }
    }
    if let Some(group) = pattern.matching_group {
        let count = quantity(group.output_count, "Output", "Outputs");
        ui.label(format!("{count} mit je {}", btc(group.value_sat)));
        ui.label(format!(
            "{} in dieser Gruppe",
            script_count(group.distinct_scripts)
        ));
    } else if features.relevant_output_count > 1 {
        ui.label(script_count(features.distinct_scripts));
        ui.label(quantity(
            features.distinct_amounts,
            "unterschiedlicher Betrag",
            "unterschiedliche Beträge",
        ));
    }
    if visible_kind.is_none() {
        return;
    }
    ui.add_space(4.0);
    ui.strong("Mögliche Erklärungen");
    for &reason in pattern.interpretations() {
        ui.label(format!("• {}", explanation(reason)));
    }
}

fn script_count(count: usize) -> String {
    quantity(
        count,
        "unterschiedliches Ausgabeskript",
        "unterschiedliche Ausgabeskripte",
    )
}

fn explanation(reason: TransactionInterpretation) -> &'static str {
    use TransactionInterpretation::*;
    match reason {
        FullTransfer => "Vollständige Überweisung",
        ExactPayment => "Exakte Zahlung",
        WalletTransfer => "Wallet-Transfer",
        PaymentWithoutChange => "Zahlung ohne Wechselgeld",
        PaymentWithChange => "Zahlung mit Wechselgeld",
        MultipleRecipients => "Zahlung an mehrere Empfänger",
        ExchangePayout => "Börsenauszahlung",
        MiningPoolPayout => "Mining-Pool-Auszahlung",
        OtherBatchPayment => "Andere gebündelte Zahlungen",
        CombiningSmallBalances => "Zusammenführung kleiner Guthaben",
        CombiningDeposits => "Zusammenführung eingegangener Zahlungen",
        PaymentFromSmallBalances => "Zahlung aus vielen kleinen Guthaben",
        ConsolidationAndBatchPayment => "Kombination aus Konsolidierung und Sammelzahlung",
        CollaborativeTransaction => "Gemeinschaftliche Transaktion",
        CoinJoin => "CoinJoin",
        EqualBatchPayment => "Gleichartige Sammelzahlung",
        BalanceSplit => "Aufteilung von Guthaben",
        SimilarPayments => "Gleichartige Zahlungen",
        DataAnchoring => "Verankerung von Daten",
        ProtocolInformation => "Protokollinformationen",
    }
}
