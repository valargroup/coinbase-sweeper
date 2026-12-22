//! zcashd-compat and zecd expose PQ transparent coins through the unified wallet RPCs.

mod common;

use std::{fs, path::Path};

use coinbase_sweeper::{
    amount::Zat,
    txcheck::{check_refill, check_sweep},
};
use common::fake_rpc::*;
use serde_json::{json, Value};

// The pq_only lookup vector from zakura-address.
const PQ: &str =
    "tu1yweadkt6xp0s309relwhm44njehv35xdy64edhdmt9kwezxzyl3ecd6xnr3tapsgwqfv8u3j4dserc6h8ctuvh58";
const COMMITMENT: &str = "202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f";

fn run(command: &str, cfg: &Path) -> (i32, String) {
    run_bin(&[command, "--config", cfg.to_str().unwrap(), "--once"])
}

fn coin(txid: &str, confirmations: u32) -> Value {
    json!({"pool":"pq","address":PQ,"txid":txid,"outindex":2,
        "spendable":true,"amount":4,"confirmations":confirmations})
}

fn history(f: &FakeRpc) {
    f.on("gettransaction", |p| {
        let reward = p[0].as_str().unwrap().starts_with("reward");
        let category = if reward { "generate" } else { "receive" };
        Reply::Ok(json!({"confirmations": 100, "generated": reward,
            "pqdetails":[{"vout":2,"category":category,"address":PQ,"amountZat":400000000}]}))
    });
}

fn sweep_tx() -> Value {
    let mut tx = v6_sweep_tx();
    tx["version"] = json!(7);
    tx["vin"] = json!([]);
    tx["pqvin"] = json!([{"txid":"reward","vout":2}]);
    tx["ironwood"]["valueBalanceZat"] = json!(-399985000);
    tx
}

fn refill_tx(amount: u64) -> Value {
    let mut tx = v6_refill_tx(DEST, amount);
    tx["version"] = json!(7);
    tx["vout"] = json!([]);
    tx["pqvout"] = json!([{"valueZat":amount,"format":0,"scheme":1,"commitment":COMMITMENT}]);
    tx
}

#[test]
fn mixed_sources_query_separate_wallet_indexes_and_shield_explicitly() {
    let f = healthy_sweep_wallet(0);
    history(&f);
    f.on("z_listunspent", |_| {
        Reply::Ok(json!([coin("reward", 100), coin("payment", 120)]))
    });
    f.on("z_shieldcoinbase", |_| {
        Reply::Ok(json!({"opid":"opid-pq","shieldingUTXOs":1,
        "shieldingValue":4,"remainingUTXOs":0,"remainingValue":0}))
    });
    f.on("getrawtransaction", |_| Reply::Ok(sweep_tx()));
    let dir = tempfile::tempdir().unwrap();
    let cfg = sweep_config(dir.path(), &f.url, "");
    let text = fs::read_to_string(&cfg)
        .unwrap()
        .replace(TADDR, &format!(r#"{TADDR}", "{PQ}"#));
    fs::write(&cfg, text).unwrap();
    let (code, err) = run("sweep", &cfg);
    assert_eq!(code, 0, "{err}");
    assert_eq!(f.params("listunspent")[0][2], json!([TADDR]));
    assert_eq!(
        f.params("z_listunspent")[0],
        json!([100, 9999999, false, [PQ]])
    );
    assert_eq!(f.calls("z_shieldcoinbase"), 1);
    assert_eq!(f.params("z_shieldcoinbase")[0][0], PQ);
}

/// zecd lists rewards before they mature, marked as not spendable. zcashd leaves them out.
#[test]
fn check_counts_immature_rewards_that_the_wallet_lists() {
    let immature = |txid: &str, confirmations| {
        let mut c = coin(txid, confirmations);
        c["spendable"] = json!(false);
        c
    };
    let check = |coins: Value| {
        let f = healthy_sweep_wallet(0);
        history(&f);
        f.on("z_listunspent", move |_| Reply::Ok(coins.clone()));
        let dir = tempfile::tempdir().unwrap();
        let cfg = sweep_config(dir.path(), &f.url, "");
        fs::write(&cfg, fs::read_to_string(&cfg).unwrap().replace(TADDR, PQ)).unwrap();
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_coinbase-sweeper"))
            .args(["sweep", "--config", cfg.to_str().unwrap(), "--check"])
            .env("SWEEPER_RPC_PASSWORD", "pw")
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.code(), String::from_utf8(text).unwrap())
    };

    let (code, out) = check(json!([coin("reward", 100), immature("reward-2", 99)]));
    assert_eq!(code, Some(0), "{out}");
    assert!(
        out.contains("mature_unswept=1 mature_amount=4.00000000"),
        "{out}"
    );
    assert!(
        out.contains("immature=1 immature_amount=4.00000000"),
        "{out}"
    );

    let (code, out) = check(json!([coin("reward", 100)]));
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("immature=unknown"), "{out}");

    // A mature reward or an ordinary payment that cannot be spent is still an error.
    for odd in [immature("reward", 100), immature("payment", 5)] {
        let (code, out) = check(json!([odd]));
        assert_eq!(code, Some(2), "{out}");
        assert!(out.contains("the wallet cannot spend"), "{out}");
    }
}

#[test]
fn top_up_includes_pending_pq_receipts_and_excludes_mining_rewards() {
    let f = healthy_refill_wallet("100", "0");
    history(&f);
    f.on("z_listunspent", |p| {
        if p.get(3).is_some() {
            Reply::Ok(json!([coin("reward", 100), coin("payment", 0)]))
        } else {
            Reply::Ok(json!([{"pool":"ironwood","txid":"note","outindex":0}]))
        }
    });
    f.on("getrawtransaction", |_| Reply::Ok(refill_tx(2_100_000_000)));
    let dir = tempfile::tempdir().unwrap();
    let cfg = refill_config(dir.path(), &f.url);
    fs::write(&cfg, fs::read_to_string(&cfg).unwrap().replace(DEST, PQ)).unwrap();
    let (code, err) = run("refill", &cfg);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        f.params("z_listunspent")[0],
        json!([0, 9999999, false, [PQ]])
    );
    let send = &f.params("z_sendmany")[0];
    assert_eq!(send[1][0]["address"], PQ);
    assert_eq!(send[1][0]["amount"].to_string(), "21.00000000");
    assert_eq!(send[4], "AllowRevealedRecipients");
    assert_eq!(f.calls("listunspent"), 0);
}

#[test]
fn unknown_pq_origin_stops_top_up() {
    let f = healthy_refill_wallet("100", "0");
    f.on("z_listunspent", |_| {
        Reply::Ok(json!([coin("unknown", 100)]))
    });
    let dir = tempfile::tempdir().unwrap();
    let cfg = refill_config(dir.path(), &f.url);
    fs::write(&cfg, fs::read_to_string(&cfg).unwrap().replace(DEST, PQ)).unwrap();
    let (code, err) = run("refill", &cfg);
    assert_ne!(code, 0, "{err}");
    assert!(err.contains("missing PQ output"), "{err}");
    assert_eq!(f.calls("z_sendmany"), 0);
}

#[test]
fn a_missing_operation_and_spent_note_leave_a_pq_refill_unresolved() {
    let f = healthy_refill_wallet("100", "0");
    f.on("z_listunspent", |_| Reply::Ok(json!([coin("payment", 0)])));
    let dir = tempfile::tempdir().unwrap();
    let cfg = refill_config(dir.path(), &f.url);
    interrupted_state(dir.path(), None, true, 900);
    for path in [&cfg, &dir.path().join("state/refill.state")] {
        fs::write(path, fs::read_to_string(path).unwrap().replace(DEST, PQ)).unwrap();
    }
    for _ in 0..2 {
        let (code, err) = run("refill", &cfg);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("event=refill_unsettled"), "{err}");
    }
    assert_eq!(f.calls("z_sendmany"), 0);
}

#[test]
fn external_pq_requires_confirmation_and_respects_both_caps() {
    let f = healthy_refill_wallet("100", "0");
    f.on("z_validateaddress", |p| {
        Reply::Ok(json!({"isvalid":true,"ismine":p[0]!=PQ}))
    });
    f.on("getrawtransaction", |_| Reply::Ok(refill_tx(3_000_000_000)));
    let dir = tempfile::tempdir().unwrap();
    let cfg = refill_config(dir.path(), &f.url);
    let text = fs::read_to_string(&cfg)
        .unwrap()
        .replace(DEST, PQ)
        .replace("top_up", "drain_above")
        .replace("low_water = 10\ntarget = 25", "reserve = 50")
        .replace("max_per_day = 100", "max_per_day = 30");
    fs::write(&cfg, &text).unwrap();
    let (code, err) = run("refill", &cfg);
    assert_ne!(code, 0);
    assert!(err.contains("external_destination"), "{err}");
    assert_eq!(f.calls("z_sendmany"), 0);
    fs::write(&cfg, format!("{text}\nexternal_destination = \"{PQ}\"\n")).unwrap();
    for _ in 0..2 {
        let (code, err) = run("refill", &cfg);
        assert_eq!(code, 0, "{err}");
    }
    assert_eq!(f.calls("z_sendmany"), 1);
    assert_eq!(
        f.params("z_sendmany")[0][1][0]["amount"].to_string(),
        "30.00000000"
    );
}

#[test]
fn sweep_checks_the_input_pool_and_forbids_public_outputs() {
    let mut tx = sweep_tx();
    check_sweep(&tx, None, PQ).unwrap();
    assert!(check_sweep(&tx, None, TADDR).is_err());
    assert!(check_sweep(&v6_sweep_tx(), None, PQ).is_err());
    tx["pqvout"] = json!([{}]);
    assert!(check_sweep(&tx, None, PQ).is_err());
}

#[test]
fn refill_checks_public_inputs_outputs_amount_and_fee() {
    let check = |tx: &Value| check_refill(tx, PQ, true, Zat(100), Zat(15000));
    let tx = refill_tx(100);
    check(&tx).unwrap();
    assert!(check_refill(&tx, DEST, true, Zat(100), Zat(15000)).is_err());
    assert!(check(&refill_tx(99)).is_err());
    for (path, value) in [
        ("/pqvout/0/commitment", json!("00".repeat(32))),
        ("/pqvout/0/format", json!(1)),
        ("/pqvout/0/scheme", json!(2)),
        ("/version", json!(6)),
        ("/vout", json!([{"valueZat":1}])),
        ("/ironwood/valueBalanceZat", json!(15101)),
    ] {
        let mut bad = tx.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert!(check(&bad).is_err(), "{path}");
    }
    let mut bad = tx;
    bad["pqvin"] = json!([{}]);
    assert!(check(&bad).is_err());
}
