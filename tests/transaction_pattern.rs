use bitcoin::{Amount, ScriptBuf, TxOut};
use bitcoin_genealogy_explorer::transaction_pattern::{
    TransactionInterpretation, TransactionPatternKind as Kind, classify,
};

fn outputs(values: &[u64]) -> Vec<TxOut> {
    values
        .iter()
        .enumerate()
        .map(|(i, &value)| output(value, i))
        .collect()
}

fn output(value: u64, script: usize) -> TxOut {
    TxOut {
        value: Amount::from_sat(value),
        script_pubkey: ScriptBuf::from_bytes(vec![0x51, (script & 255) as u8, (script >> 8) as u8]),
    }
}

fn unique(n: usize) -> Vec<TxOut> {
    outputs(&(1..=n as u64).collect::<Vec<_>>())
}

#[test]
fn base_patterns_and_boundaries() {
    for (inputs, count, kind, visible) in [
        (1, 1, Kind::SingleTransfer, false),
        (3, 1, Kind::SingleTransfer, false),
        (4, 1, Kind::SmallConsolidation, true),
        (5, 1, Kind::SmallConsolidation, true),
        (6, 1, Kind::SmallConsolidation, true),
        (9, 1, Kind::SmallConsolidation, true),
        (10, 1, Kind::Consolidation, true),
        (11, 1, Kind::Consolidation, true),
        (43, 1, Kind::Consolidation, true),
        (1, 2, Kind::StandardPayment, false),
        (2, 2, Kind::StandardPayment, false),
        (5, 2, Kind::StandardPayment, false),
        (6, 2, Kind::ManyInputPayment, true),
        (7, 2, Kind::ManyInputPayment, true),
        (2, 3, Kind::MultiplePayment, true),
        (2, 4, Kind::MultiplePayment, true),
        (2, 9, Kind::MultiplePayment, true),
        (1, 10, Kind::BatchPayment, true),
        (2, 11, Kind::BatchPayment, true),
        (2, 87, Kind::BatchPayment, true),
        (6, 3, Kind::Complex, true),
        (15, 12, Kind::Complex, true),
        (10, 29, Kind::Complex, true),
        (10, 30, Kind::BatchPayment, true),
        (10, 31, Kind::BatchPayment, true),
    ] {
        let pattern = classify(false, inputs, &unique(count)).unwrap();
        assert_eq!(pattern.kind, kind, "{inputs} inputs, {count} outputs");
        assert_eq!(pattern.visible_kind(), visible.then_some(kind));
    }
}

#[test]
fn specific_patterns_thresholds_and_priority() {
    for (inputs, equal, total, kind) in [
        (4, 5, 5, Kind::Split),
        (5, 5, 5, Kind::EqualAmounts),
        (6, 5, 5, Kind::EqualAmounts),
        (5, 4, 5, Kind::Split),
        (1, 3, 5, Kind::MultiplePayment),
        (1, 4, 5, Kind::Split),
        (1, 5, 6, Kind::Split),
        (1, 4, 4, Kind::MultiplePayment),
        (6, 5, 17, Kind::Complex),
        (6, 6, 20, Kind::EqualAmounts),
        (6, 7, 20, Kind::EqualAmounts),
        (12, 10, 15, Kind::EqualAmounts),
        (1, 20, 20, Kind::Split),
    ] {
        let values: Vec<_> = (0..total)
            .map(|i| if i < equal { 1 } else { i as u64 + 2 })
            .collect();
        let pattern = classify(false, inputs, &outputs(&values)).unwrap();
        assert_eq!(pattern.kind, kind, "{inputs} inputs, {equal}/{total} equal");
        assert_eq!(
            pattern.matching_group.is_some(),
            matches!(kind, Kind::EqualAmounts | Kind::Split)
        );
        if kind == Kind::EqualAmounts {
            assert!(
                pattern
                    .interpretations()
                    .contains(&TransactionInterpretation::CoinJoin)
            );
        }
    }
    let same_script: Vec<_> = (0..5).map(|_| output(1, 0)).collect();
    assert_eq!(classify(false, 5, &same_script).unwrap().kind, Kind::Split);
    let four_scripts: Vec<_> = (0..5).map(|i| output(1, i % 4)).collect();
    assert_eq!(
        classify(false, 6, &four_scripts).unwrap().kind,
        Kind::Complex
    );
}

#[test]
fn features_ties_and_order_independence() {
    let mut items = vec![
        output(10, 1),
        output(10, 1),
        output(20, 1),
        output(20, 2),
        output(30, 3),
        output(30, 4),
        output(0, 9),
    ];
    items.push(TxOut {
        value: Amount::ZERO,
        script_pubkey: ScriptBuf::from_bytes(vec![0x6a]),
    });
    let pattern = classify(false, 2, &items).unwrap();
    assert_eq!(
        (
            pattern.features.input_count,
            pattern.features.output_count,
            pattern.features.relevant_output_count,
            pattern.features.op_return_count
        ),
        (2, 8, 6, 1)
    );
    assert_eq!(
        (
            pattern.features.distinct_scripts,
            pattern.features.distinct_amounts
        ),
        (4, 3)
    );
    let group = pattern.features.largest_group.unwrap();
    assert_eq!(
        (group.value_sat, group.output_count, group.distinct_scripts),
        (20, 2, 2)
    );
    items.reverse();
    let reversed = classify(false, 2, &items).unwrap();
    assert_eq!(reversed.kind, pattern.kind);
    let group = reversed.features.largest_group.unwrap();
    assert_eq!(
        (group.value_sat, group.output_count, group.distinct_scripts),
        (20, 2, 2)
    );
}

#[test]
fn data_outputs_and_missing_data() {
    let data = TxOut {
        value: Amount::ZERO,
        script_pubkey: ScriptBuf::from_bytes(vec![0x6a]),
    };
    assert!(classify(true, 1, &unique(30)).is_none());
    assert!(classify(false, 0, &unique(1)).is_none());
    assert!(classify(false, 1, &[]).is_none());
    assert!(classify(false, 1, &[output(0, 1)]).is_none());
    let pure = classify(false, 1, std::slice::from_ref(&data)).unwrap();
    assert_eq!(pure.kind, Kind::DataOutput);
    assert_eq!(pure.visible_kind(), Some(Kind::DataOutput));
    assert!(
        pure.interpretations()
            .contains(&TransactionInterpretation::DataAnchoring)
    );
    let mixed = classify(false, 1, &[data.clone(), output(0, 2)]).unwrap();
    assert_eq!(mixed.kind, Kind::DataOutput);
    assert_eq!(mixed.features.op_return_count, 1);
    assert_eq!(mixed.features.output_count, 2);
    assert_eq!(mixed.features.largest_group, None);
    for (n, kind, visible) in [
        (2, Kind::StandardPayment, Kind::DataOutput),
        (10, Kind::BatchPayment, Kind::BatchPayment),
    ] {
        let mut items = unique(n);
        items.push(data.clone());
        let pattern = classify(false, 2, &items).unwrap();
        assert_eq!(pattern.kind, kind);
        assert_eq!(pattern.visible_kind(), Some(visible));
        assert_eq!(pattern.features.op_return_count, 1);
        assert_eq!(pattern.interpretations(), visible.interpretations());
    }
}

#[test]
fn percentage_boundaries_and_selected_groups() {
    for (inputs, equal, expected) in [
        (6, 29, Kind::BatchPayment),
        (6, 30, Kind::EqualAmounts),
        (6, 31, Kind::EqualAmounts),
        (1, 79, Kind::BatchPayment),
        (1, 80, Kind::Split),
        (1, 81, Kind::Split),
    ] {
        let values: Vec<_> = (0..100)
            .map(|i| if i < equal { 1 } else { i as u64 + 2 })
            .collect();
        let pattern = classify(false, inputs, &outputs(&values)).unwrap();
        assert_eq!(pattern.kind, expected, "{inputs} inputs, {equal}% equal");
        if let Some(group) = pattern.matching_group {
            assert_eq!(
                (group.value_sat, group.output_count, group.distinct_scripts),
                (1, equal, equal)
            );
        } else {
            assert_eq!(expected, Kind::BatchPayment);
        }
    }

    let mut items: Vec<_> = (0..40).map(|_| output(10, 0)).collect();
    items.extend((0..30).map(|i| output(20, i)));
    items.extend((0..30).map(|i| output(100 + i as u64, i)));
    let pattern = classify(false, 6, &items).unwrap();
    assert_eq!(pattern.kind, Kind::EqualAmounts);
    let largest = pattern.features.largest_group.unwrap();
    assert_eq!(
        (
            largest.value_sat,
            largest.output_count,
            largest.distinct_scripts
        ),
        (10, 40, 1)
    );
    let matching = pattern.matching_group.unwrap();
    assert_eq!(
        (
            matching.value_sat,
            matching.output_count,
            matching.distinct_scripts
        ),
        (20, 30, 30)
    );
    items.reverse();
    assert_eq!(classify(false, 6, &items), Some(pattern));
}

#[test]
fn positive_data_and_zero_values_are_excluded_from_structure() {
    let data = TxOut {
        value: Amount::from_sat(99),
        script_pubkey: ScriptBuf::from_bytes(vec![0x6a]),
    };
    let items = vec![output(50, 1), output(0, 2), data];
    assert!(classify(true, 1, &items).is_none());
    let pattern = classify(false, 1, &items).unwrap();
    assert_eq!(pattern.kind, Kind::SingleTransfer);
    assert_eq!(pattern.visible_kind(), Some(Kind::DataOutput));
    assert_eq!(
        (
            pattern.features.output_count,
            pattern.features.relevant_output_count,
            pattern.features.op_return_count
        ),
        (3, 1, 1)
    );
    assert_eq!(
        (
            pattern.features.distinct_scripts,
            pattern.features.distinct_amounts
        ),
        (1, 1)
    );
    let group = pattern.features.largest_group.unwrap();
    assert_eq!(
        (group.value_sat, group.output_count, group.distinct_scripts),
        (50, 1, 1)
    );
    assert_eq!(pattern.matching_group, None);
}

#[test]
fn input_and_distinct_script_boundaries() {
    for (inputs, expected) in [(4, Kind::SmallConsolidation), (7, Kind::SmallConsolidation)] {
        assert_eq!(classify(false, inputs, &unique(1)).unwrap().kind, expected);
    }
    for (scripts, expected) in [
        (4, Kind::Complex),
        (5, Kind::EqualAmounts),
        (6, Kind::EqualAmounts),
    ] {
        let items: Vec<_> = (0..6).map(|i| output(1, i % scripts)).collect();
        let pattern = classify(false, 6, &items).unwrap();
        assert_eq!(pattern.kind, expected, "{scripts} distinct scripts");
        assert_eq!(pattern.features.distinct_scripts, scripts);
    }
    let items: Vec<_> = (0..5).map(|_| output(1, 0)).collect();
    for (inputs, expected) in [(5, Kind::Split), (6, Kind::Complex)] {
        assert_eq!(classify(false, inputs, &items).unwrap().kind, expected);
    }
}

#[test]
fn small_consolidation_interpretations_and_data_outputs() {
    let data = TxOut {
        value: Amount::from_sat(99),
        script_pubkey: ScriptBuf::from_bytes(vec![0x6a]),
    };
    for inputs in 4..=9 {
        let pattern = classify(false, inputs, &[output(50, 1)]).unwrap();
        assert_eq!(pattern.kind, Kind::SmallConsolidation);
        assert_eq!(
            pattern.interpretations(),
            &[
                TransactionInterpretation::CombiningSmallBalances,
                TransactionInterpretation::PaymentWithoutChange,
            ]
        );
        let mixed = classify(false, inputs, &[output(50, 1), output(0, 2), data.clone()]).unwrap();
        assert_eq!(mixed.kind, Kind::SmallConsolidation);
        assert_eq!(mixed.features.relevant_output_count, 1);
        assert_eq!(mixed.features.op_return_count, 1);
        assert_eq!(mixed.visible_kind(), Some(Kind::SmallConsolidation));
    }
}
