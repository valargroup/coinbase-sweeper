# Changelog

## [Unreleased]

## [0.2.1] - 2026-12-22

### Fixed

- `sweep --check` works with zecd while PQ mining rewards are maturing. zecd lists
  those rewards as not spendable, which `--check` treated as an error. It now
  reports how many there are. Sweeping PQ rewards with zecd requires v0.12.0-rc5
  or later.

## [0.2.0] - 2026-12-19

### Added

- Sweep mature PQ transparent rewards into Ironwood with zcashd-compat v1.4.1.
  Keep legacy addresses alongside PQ-only addresses while migrating.
- Refill a PQ-only or legacy transparent payout address from Ironwood. The
  sweeper checks the public receiver, amount and fee after each transfer.

Existing configurations keep working. Source builds require Rust 1.97 or later.
See the [pool guide](https://github.com/valargroup/coinbase-sweeper/blob/v0.2.0/docs/POOL_GUIDE.md#pq-transparent-addresses)
for setup and verification.

## [0.1.0] - 2026-11-26

First release of coinbase-sweeper for Zcash mining pools using zecd with mining-pool
support or zcashd with Ironwood support. Downloads include static Linux binaries
for amd64 and arm64, an example config, systemd service units, and SHA-256 checksums.

### Added

- `sweep` shields mature transparent mining rewards into Ironwood.
- `refill` funds the payout wallet from Ironwood with configurable reserves and
  transfer caps. It checks the prior operation after a restart before sending again.
- Both commands support configuration checks, dry runs, and one-cycle or service
  operation. The wallet holds the keys, signs transactions, and pays ZIP 317 fees.

See the [pool guide](https://github.com/valargroup/coinbase-sweeper/blob/v0.1.0/docs/POOL_GUIDE.md)
for setup and migration.
