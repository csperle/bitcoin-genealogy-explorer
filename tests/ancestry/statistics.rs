use super::*;

#[test]
fn statistics_distinguish_coinbase_siblings_and_missing_root_values() {
    let empty = Ancestry::new([]).statistics();
    assert_eq!(empty.deepest_layer, None);
    assert_eq!(empty.received_sat, Some(0));

    let mut first = output(1, 0, 0);
    let mut sibling = output(1, 0, 1);
    first.metadata.value_sat = Some(u64::MAX);
    let missing_value = Ancestry::new([first.clone(), sibling.clone()]).statistics();
    assert_eq!(missing_value.received_sat, None);
    assert_eq!(missing_value.coinbase_outputs, 2);
    assert_eq!(missing_value.coinbase_transactions, 1);
    assert_eq!(missing_value.coinbase_blocks, 1);
    assert_eq!(missing_value.pending, 0);
    assert_eq!(missing_value.inspected, 0);
    assert_eq!(missing_value.open_inputs, 0);

    sibling.metadata.value_sat = Some(1);
    let both_values = Ancestry::new([first, sibling]).statistics();
    assert_eq!(both_values.received_sat, Some(u128::from(u64::MAX) + 1));
}

#[test]
fn sums_only_unspent_roots_and_preserves_unknown_amounts() {
    let mut first = output(1, 1, 0);
    first.metadata.history_spend_status = SpendStatus::Unspent;
    first.metadata.value_sat = Some(1_000);
    let mut second = output(2, 1, 0);
    second.metadata.history_spend_status = SpendStatus::Unspent;
    second.metadata.value_sat = Some(2_001);
    let mut spent = output(3, 1, 0);
    spent.metadata.history_spend_status = SpendStatus::Spent;
    spent.metadata.value_sat = Some(5_000);
    let unknown = output(4, 1, 0);

    let mut source = LocalSource::default();
    source.link(&second, std::slice::from_ref(&first));
    let mut graph = Ancestry::new([first.clone(), second.clone(), spent, unknown]);
    let statistics = graph.statistics();
    assert_eq!(statistics.unspent_sat, Some(3_001));
    assert_eq!(statistics.received_sat, None);
    assert_eq!(statistics.root_spend_counts.unknown, 1);
    graph.trace_layer_with_updates(0, &mut source, &AtomicBool::new(false), |_| {});
    assert_eq!(graph.statistics().unspent_sat, Some(2_001));

    second.metadata.value_sat = None;
    assert_eq!(
        Ancestry::new([first, second]).statistics().unspent_sat,
        None
    );
    assert_eq!(Ancestry::new([]).statistics().unspent_sat, Some(0));
}

#[test]
fn groups_coinbase_occurrences_by_utc_year_and_subsidy_epoch() {
    let mut before = output(1, 0, 0);
    before.block_height = 839_999;
    before.metadata.block_time = Some(1_704_067_199); // 2023-12-31 23:59:59 UTC

    let mut after = output(2, 0, 0);
    after.txid = before.txid;
    after.block_height = 840_000;
    after.metadata.block_time = Some(1_704_067_200); // 2024-01-01 00:00:00 UTC
    let mut sibling = after.clone();
    sibling.id.index = 1;
    sibling.metadata.block_time = None;

    let mut undated = output(3, 0, 0);
    undated.block_height = 840_001;
    let non_coinbase = output(4, 1, 0);
    let graph = Ancestry::new([before, sibling, after, undated, non_coinbase]);

    let summary = graph.coinbase_summary();
    let distribution = summary.distribution;
    assert_eq!(distribution.by_utc_year, [(2023, 1), (2024, 1)].into());
    assert_eq!(distribution.unknown_year, 1);
    assert_eq!(
        distribution.by_epoch_start,
        [(630_000, 1), (840_000, 2)].into()
    );
    assert_eq!(summary.block_heights, Some((839_999, 840_001)));
    assert_eq!(
        summary.dated_origins,
        Some((
            DatedCoinbase {
                block_time: 1_704_067_199,
                block_height: 839_999
            },
            DatedCoinbase {
                block_time: 1_704_067_200,
                block_height: 840_000
            },
        )),
    );
}

#[test]
fn separates_coinbase_timestamp_extremes_from_block_height_extremes() {
    let mut first = output(1, 0, 0);
    first.metadata.block_time = Some(200);
    let mut earlier_time = output(2, 0, 0);
    earlier_time.metadata.block_time = Some(100);
    let mut tied = output(3, 0, 0);
    tied.metadata.block_time = first.metadata.block_time;
    let undated = output(4, 0, 0);

    let empty = Ancestry::new([output(5, 1, 0)]).coinbase_summary();
    assert_eq!(empty, CoinbaseSummary::default());
    let undated_only = Ancestry::new([undated.clone()]).coinbase_summary();
    assert_eq!(undated_only.dated_origins, None);
    assert_eq!(
        undated_only.block_heights,
        Some((undated.block_height, undated.block_height))
    );
    assert_eq!(undated_only.distribution.unknown_year, 1);

    let expected_heights = (first.block_height, undated.block_height);
    let expected_dates = (
        DatedCoinbase {
            block_time: 100,
            block_height: earlier_time.block_height,
        },
        DatedCoinbase {
            block_time: 200,
            block_height: tied.block_height,
        },
    );
    let outputs = [first, earlier_time, tied, undated];
    let forward = Ancestry::new(outputs.clone()).coinbase_summary();
    let backward = Ancestry::new(outputs.into_iter().rev()).coinbase_summary();
    assert_eq!(forward.block_heights, Some(expected_heights));
    assert_eq!(forward.dated_origins, Some(expected_dates));
    assert_eq!(forward, backward);
}
