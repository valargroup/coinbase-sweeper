"""Exercise PQ and legacy sweep/refill using the zcashd-compat Regtest helpers."""

import argparse
from contextlib import ExitStack
from pathlib import Path
import subprocess
import tempfile

from wallet_pq_recovery import issue, submit_reward
from wallet_pq_spend import NU8_HEIGHT, Pair, setup, wait_for


def run(pair, command, source, ironwood, destination):
    config = pair.root / "sweeper.toml"
    config.write_text(f'''shielded_address = "{ironwood}"
[rpc]
url = "http://127.0.0.1:{pair.wallet_port}/"
cookie_file = "{pair.cookie}"
[general]
state_dir = "{pair.root / 'sweeper'}"
[sweep]
coinbase_addresses = ["{source}"]
min_inputs = 1
max_inputs = 1
max_batches_per_cycle = 1
alert_unswept_zec = 1000
[refill]
mode = "top_up"
destination = "{destination}"
low_water = 0.01
target = 0.05
minconf = 1
max_per_transfer = 1
max_per_day = 2
''')
    subprocess.run([pair.args.sweeper, command, "--config", config, "--once"],
                   check=True, timeout=180)


def confirm(pair, restart=None):
    """Restart on a pending transfer and mine only once the new process sees it."""
    txid, = wait_for(lambda: pair.zakura("getrawmempool"), "the sweeper transaction")
    if restart is None:
        pair.mine()
    else:
        args = [pair.args.sweeper, restart, "--config", pair.root / "sweeper.toml", "--once"]
        log = pair.root / "restart.log"
        with log.open("w") as stderr, subprocess.Popen(args, stderr=stderr) as proc:
            try:
                waiting = f"event=wait_confirmation cmd={restart} txid={txid}"
                wait_for(lambda: waiting in log.read_text() or proc.poll() is not None,
                         "restart to recognize the pending transaction")
                assert waiting in log.read_text(), log.read_text()
                assert pair.zakura("getrawmempool") == [txid]
                pair.mine()
                assert proc.wait(timeout=60) == 0, log.read_text()
                assert not pair.zakura("getrawmempool")
            finally:
                if proc.poll() is None:
                    proc.kill()
    assert pair.wallet("gettransaction", txid)["confirmations"] == 1
    return pair.tx(txid)


def exercise(pair):
    with ExitStack() as initial:
        keys = setup(pair, initial)
        hold = pair.wallet("z_getaddressforaccount", keys["b"], ["orchard"])["address"]
        accounts = [pair.wallet("z_getnewaccount")["account"] for _ in range(2)]
        for account in accounts:
            pair.wallet("z_getaddressforaccount", account, ["orchard"])
    pair.start(keys["miner"])
    pair.mine_to(NU8_HEIGHT)
    reward, first, second = issue(pair, [(a, "high-volume") for a in [keys["c"], *accounts]])
    txid, _ = submit_reward(pair, reward)
    pair.mine(98)
    assert pair.wallet("gettransaction", txid)["confirmations"] == 99
    run(pair, "sweep", reward, hold, first)
    assert not pair.zakura("getrawmempool")
    pair.mine()
    assert pair.wallet("gettransaction", txid)["confirmations"] == 100
    for source, shielded, legacy, pq in [
        (reward, hold, keys["taddr2"], first),
        (keys["miner"], keys["a_orchard"], keys["taddr3"], second),
    ]:
        run(pair, "sweep", source, shielded, pq)
        tx = confirm(pair, "sweep" if source == reward else None)
        assert tx["ironwood"]["valueBalanceZat"] < 0
        if source == reward:
            assert tx["pqvin"][0]["txid"] == txid
        else:
            assert len(tx["vin"]) == 1
        for dest in [legacy, pq]:
            run(pair, "refill", source, shielded, dest)
            tx = confirm(pair, "refill" if dest == pq else None)
            output, = tx["pqvout" if dest == pq else "vout"]
            assert output["valueZat"] == 5_000_000
            run(pair, "refill", source, shielded, dest)
            assert not pair.zakura("getrawmempool")
            print("PASS", "PQ" if source == reward else "legacy", "to",
                  "PQ" if dest == pq else "legacy")


def main(argv=None):
    if not __debug__:
        raise RuntimeError("Run without -O to enable transaction checks")
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ["zcashd", "zakurad", "sweeper"]:
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args(argv)
    with tempfile.TemporaryDirectory() as root, ExitStack() as stack:
        exercise(Pair(args, Path(root), stack))


if __name__ == "__main__":
    main()
