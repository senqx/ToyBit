# ToyBit

A Bitcoin-inspired educational cryptocurrency written in **Rust** for the AUA blockchain project.

ToyBit is a compact, end-to-end implementation intended to make the core ideas behind a blockchain tangible: wallets, digital signatures, UTXO transactions, blocks, proof of work, peer-to-peer communication, and a local web interface.

> [!WARNING]
> **Educational software — not for real funds or production use.** The cryptographic and consensus code is implemented for learning, has not been independently audited, and is not suitable for adversarial or untrusted networks. In particular, the secp256k1 implementation uses general-purpose big integers and is not constant-time.

## Contents

- [Features](#features)
- [Project scope](#project-scope)
- [Quick start](#quick-start)
- [Run tests](#run-tests)
- [Run multiple nodes](#run-multiple-nodes)
- [Web interface](#web-interface)
- [How it works](#how-it-works)
- [Repository layout](#repository-layout)
- [Security and limitations](#security-and-limitations)
- [Videos](#videos)

## Features

- **Rust implementation** with a command-line interface and local HTTP interface.
- **BLAKE2s-256**, implemented in this repository (RFC 7693).
- **ECDSA over secp256k1**, implemented in this repository.
- Wallet key generation, public-key validation, and address derivation.
- **UTXO transactions** with multiple inputs and outputs, signatures, ownership checks, and double-spend validation.
- Genesis allocation, block construction, and fixed-target proof of work.
- Sequential, single-threaded CPU mining.
- TCP peer communication with transaction and block gossip.
- Persistent chain state and unit/integration tests.

### Important design choices

- Coins are created **only once**, by the genesis allocation.
- Ordinary blocks do **not** issue mining rewards.
- Transactions have **no fees**; inputs must equal outputs.
- The network uses a fixed difficulty of **16 leading zero bits**.
- Blocks commit to the ordered transaction list with a single hash; there is no Merkle tree.

## Project scope

ToyBit deliberately focuses on a small set of blockchain fundamentals. It is not a Bitcoin implementation and does not claim protocol compatibility.

| Included | Not included |
| --- | --- |
| Wallets and signed transactions | Smart contracts or transaction scripts |
| UTXO accounting and validation | SegWit |
| Blocks and proof of work | Merkle trees or Merkle proofs |
| TCP peer communication and gossip | Mining pools or parallel/GPU mining |
| Genesis-only coin creation | Mining rewards or transaction fees |
| Local web console | Staking, tokens, or exchanges |

## Quick start

### Requirements

- [Rust](https://www.rust-lang.org/tools/install) with Cargo
- Python 3 (for the one-command launcher)

### Start the node and web interface

From the repository root:

```bash
python3 run_webui.py
```

The launcher builds the Rust backend, initializes the node on first run, starts the local services, and opens the web interface in your browser.

By default, the web interface is available at:

```text
http://127.0.0.1:8000/
```

Useful launcher options:

```bash
python3 run_webui.py --port 8100
python3 run_webui.py --data-dir ./node-a --peers 127.0.0.1:8001 --genesis-address YOUR_SHARED_GENESIS_ADDRESS
python3 run_webui.py --no-browser --debug
```

Run `python3 run_webui.py --help` to see the available options.

### Genesis wallet and local data

On first run, the launcher creates a genesis wallet and saves its private key to:

```text
data/genesis-wallet.json
```

That key controls the one-time **1,000,000-unit genesis allocation**. Back it up securely. Anyone who obtains the private key can spend the allocation.

The `data/` directory contains local chain state and wallet material. **Do not commit it, share it, or put it in a public issue.** It is excluded by the repository's `.gitignore`.

### CLI examples

You can also interact with a node through the CLI:

```bash
# Generate a wallet
cargo run -- create-wallet

# Start a node (use a securely generated address)
cargo run -- start-node --port 8000 --genesis-address YOUR_64_HEX_ADDRESS --data-dir node-a

# Submit a transaction, mine a block, and check a balance
cargo run -- send YOUR_PRIVATE_KEY RECIPIENT_ADDRESS 100 --port 8000
cargo run -- mine --port 8000
cargo run -- balance RECIPIENT_ADDRESS --port 8000
```

The genesis address must be identical across all nodes participating in the same network. Keep the corresponding private key safe. Mining confirms pending transactions; it does not pay a reward.

## Run tests

Run the test suite from the repository root:

```bash
cargo test
```

Build an optimized executable with:

```bash
cargo build --release
```

## Run multiple nodes

Each node needs its own data directory and HTTP port. The TCP gossip listener uses the HTTP port plus one. All nodes in the same network must use the same genesis address and allocation parameters.

For example, run two nodes in separate terminals:

**Terminal 1 — node A**

```bash
cargo run -- start-node --port 8000 --genesis-address YOUR_SHARED_ADDRESS --data-dir node-a --peers 127.0.0.1:8101
```

**Terminal 2 — node B**

```bash
cargo run -- start-node --port 8100 --genesis-address YOUR_SHARED_ADDRESS --data-dir node-b --peers 127.0.0.1:8001
```

Both nodes are configured to connect to the other node's gossip endpoint. The initial TCP connection exchanges candidate chains; subsequent transaction and block announcements are broadcast to configured peers.

## Web interface

The responsive local console provides five views:

| View | Purpose |
| --- | --- |
| **Overview** | Chain height, pending transactions, configured peers, difficulty, and recent blocks |
| **Wallet** | Create temporary wallets, view/copy keys, check balances, and send signed transactions |
| **Block explorer** | Inspect blocks, transaction summaries, and previous-block links |
| **Network** | Inspect configured peer endpoints |
| **Mining** | Inspect the mempool and mine a block |

### Screenshots

These are illustrative UI previews rendered in Chromium. Their JSON-RPC responses are mocked sample data; they are **not screenshots of a live node**.

| Overview | Wallet |
| --- | --- |
| ![ToyBit overview](docs/screenshots/01_overview.png) | ![ToyBit wallet](docs/screenshots/02_wallet.png) |

| Block explorer | Network |
| --- | --- |
| ![ToyBit block explorer](docs/screenshots/03_explorer.png) | ![ToyBit network](docs/screenshots/04_network.png) |

| Mining | Mobile wallet |
| --- | --- |
| ![ToyBit mining](docs/screenshots/05_mining.png) | ![ToyBit mobile wallet](docs/screenshots/06_mobile_wallet.png) |

Browser-created wallets keep their private keys in the current page's JavaScript memory only. They are not written to browser storage or sent to an external service; reloading the page clears the session wallet list. The launcher-created genesis wallet is stored locally in `data/genesis-wallet.json` so the initial allocation remains spendable.

The UI uses the node's same-origin JSON-RPC endpoint and does not require an external frontend framework or CDN. The Network view displays configured peer endpoints; it does not claim that every configured peer is currently connected.

## How it works

- **Hashing:** BLAKE2s-256 is implemented in `src/hash.rs`; tests include the published empty-string and `abc` test vectors.
- **Signatures:** ECDSA/secp256k1 is implemented in `src/ecdsa.rs`. Private scalars and public points are range/curve checked; signatures use low-S normalization.
- **Addresses:** An address is BLAKE2s-256 of the 65-byte uncompressed public key.
- **Transactions:** A signature commits to the complete transaction with signature fields blanked. Each input carries its public key, which is checked against the address owning the referenced UTXO.
- **Blocks:** The block header commits to the ordered serialized transaction list using one BLAKE2s-256 hash. No Merkle tree is used.
- **Proof of work:** The target is fixed at 16 leading zero bits and checked against a node-wide constant.
- **Chain selection:** With fixed difficulty, valid chains are compared by length (equivalent to cumulative work). Equal-length chains use the lexicographically smaller tip hash as a deterministic tie-break.
- **Validation:** Candidate chains are revalidated from genesis before adoption. The mempool rejects invalid transactions and duplicate or conflicting pending spends.

For the JSON-RPC surface, see [API.md](docs/API.md). Review notes and implementation changes are documented in [REVIEW_FIXES.md](REVIEW_FIXES.md).

## Repository layout

```text
.
├── src/                 # Rust node, blockchain, crypto, wallet, and networking
│   └── assets/          # Embedded web UI template
├── tests/               # Integration tests
├── docs/                 # API notes and UI screenshots
├── scripts/              # Demo and media-generation scripts
├── demo_video/           # Recorded walkthroughs
├── run_webui.py          # Build/start launcher for node + web UI
├── Cargo.toml
└── REVIEW_FIXES.md
```

## Security and limitations

ToyBit is intentionally a learning project. It does **not** provide:

- Constant-time big-number cryptography or an independently audited cryptographic implementation.
- Production-grade peer authentication or encrypted peer transport.
- Encrypted, persistent wallet storage.
- Dynamic difficulty adjustment.
- A complete consensus protocol designed to withstand adversarial networks.
- Bitcoin network or transaction-format compatibility.

Do not use real funds. Do not expose a node to the public internet or connect it to untrusted peers. Use disposable keys and test data only.

Existing chain files that cannot be parsed or validated are not silently replaced with a new genesis chain. If you intentionally need to start over after a format change, back up the data directory first and then remove the old local data explicitly.

## Videos

- [Terminal demo — wallet creation, transaction submission, mining, and balances](demo_video/toybit_demo.mp4)
- [Architecture overview — components and transaction/block flow](demo_video/toybit_architecture.mp4)

The recordings are demonstrations, not a substitute for building the current source and running its tests.
