use crate::example;
use bitcoin::{Address, Network};
use bitcoin_genealogy_explorer::ChainCutoff;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

pub(super) const OLD_CUTOFF: ChainCutoff = ChainCutoff {
    height: 200,
    hash: [20; 32],
};
pub(super) const NEW_CUTOFF: ChainCutoff = ChainCutoff {
    height: 302,
    hash: [30; 32],
};
pub(super) const FIRST_COINBASE: u8 = 1;
pub(super) const SECOND_COINBASE: u8 = 2;
pub(super) const LATER_COINBASE: u8 = 3;
pub(super) const FIRST_PAYMENT: u8 = 4;
pub(super) const LATER_PAYMENT: u8 = 5;

pub(super) fn fixture() -> HashMap<String, Vec<u8>> {
    let target_script = example::ADDRESS
        .parse::<Address<_>>()
        .unwrap()
        .require_network(Network::Bitcoin)
        .unwrap()
        .script_pubkey();
    let script_hash = hex::encode(Sha256::digest(target_script.as_bytes()));
    let [coinbase, mut payment]: [Value; 2] = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/esplora/transactions.json"
    ))
    .unwrap();
    let target = json!({"scriptpubkey": hex::encode(target_script.as_bytes()), "value": 1000});
    let funding_output = json!({"scriptpubkey": "51", "value": 1000});
    payment["vin"][0]["prevout"] = funding_output.clone();
    let mut first_payment = payment.clone();
    first_payment["txid"] = json!(hash(FIRST_PAYMENT));
    first_payment["status"] = block_status(OLD_CUTOFF.height, 20);
    first_payment["vout"] = json!([target]);
    let mut second_input = payment["vin"][0].clone();
    second_input["txid"] = json!(hash(SECOND_COINBASE));
    first_payment["vin"] = json!([payment["vin"][0], second_input]);

    let mut later_payment = payment;
    later_payment["txid"] = json!(hash(LATER_PAYMENT));
    later_payment["status"] = block_status(NEW_CUTOFF.height, 30);
    later_payment["vout"] = json!([target]);
    later_payment["vin"][0]["txid"] = json!(hash(LATER_COINBASE));

    let mut responses = HashMap::new();
    for (id, height, block) in [
        (FIRST_COINBASE, 100, 10),
        (SECOND_COINBASE, 99, 9),
        (LATER_COINBASE, 202, 22),
    ] {
        let mut transaction = coinbase.clone();
        transaction["txid"] = json!(hash(id));
        transaction["status"] = block_status(height, block);
        transaction["vout"] = json!([funding_output]);
        responses.insert(tx_path(id), serde_json::to_vec(&transaction).unwrap());
        responses.insert(
            block_path(block, "/txids"),
            serde_json::to_vec(&[hash(id)]).unwrap(),
        );
    }

    for (transaction, id, cutoff, filler_coinbase) in [
        (&first_payment, FIRST_PAYMENT, OLD_CUTOFF, 6),
        (&later_payment, LATER_PAYMENT, NEW_CUTOFF, 7),
    ] {
        let block = cutoff.hash[0];
        responses.insert(
            block_path(block, ""),
            serde_json::to_vec(&json!({"id": hash(block), "height": cutoff.height})).unwrap(),
        );
        responses.insert(
            block_path(block, "/txids"),
            serde_json::to_vec(&[hash(filler_coinbase), hash(id)]).unwrap(),
        );
        responses.insert(block_path(block, "/txid/1"), hash(id).into_bytes());
        responses.insert(tx_path(id), serde_json::to_vec(transaction).unwrap());
    }

    responses.insert(
        format!("/scripthash/{script_hash}/txs/chain"),
        serde_json::to_vec(&[later_payment, first_payment]).unwrap(),
    );
    responses.insert(
        format!("/scripthash/{script_hash}"),
        serde_json::to_vec(&json!({
            "scripthash": script_hash,
            "chain_stats": { "tx_count": 2, "funded_txo_count": 2, "funded_txo_sum": 2000 }
        }))
        .unwrap(),
    );
    responses
}

pub(super) fn block_path(block: u8, suffix: &str) -> String {
    format!("/block/{}{suffix}", hash(block))
}

pub(super) fn tx_path(txid: u8) -> String {
    format!("/tx/{}", hash(txid))
}

fn hash(byte: u8) -> String {
    hex::encode([byte; 32])
}

pub(super) fn block_status(height: u32, block: u8) -> Value {
    json!({
        "confirmed": true,
        "block_height": height,
        "block_hash": hash(block),
        "block_time": 1_713_571_767
    })
}
