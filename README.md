# ToyBit — AUA Blockchain Project

A small Bitcoin-inspired educational cryptocurrency implemented in Rust. It demonstrates wallets, ECDSA signatures, UTXO transactions, blocks, single-threaded Proof of Work, TCP gossip, and a local web interface.

> Educational software only; not production cryptocurrency software. The handwritten elliptic-curve implementation uses general-purpose big integers and is not constant-time or independently audited.

## Build and run

Requires Rust/Cargo and Python 3.

```sh
python3 run_webui.py
```

The launcher builds and starts the Rust node and local web UI. On first run it creates a genesis wallet and stores its private key in `data/genesis-wallet.json`. Back up that key securely; it controls the one-time genesis allocation. The `data/` directory is local state and must not be committed.

Run tests with:

```sh
cargo test
```

## Project scope

- BLAKE2s-256 and ECDSA/secp256k1 implemented in this repository.
- UTXO transactions with multiple inputs and outputs; no scripts.
- Genesis-only coin creation; no mining rewards or transaction fees.
- Fixed 16-leading-zero-bit proof-of-work, mined sequentially on CPU.
- TCP peer communication and transaction/block gossip.
- Same-origin local web console; no external frontend framework or CDN.

Smart contracts, SegWit, Merkle trees, GPU/parallel mining, staking, and Bitcoin protocol compatibility are out of scope.

See `docs/API.md` and `REVIEW_FIXES.md` for implementation details and review notes.