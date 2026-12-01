# ToyBit — AUA Blockchain Project

A small Bitcoin-inspired educational cryptocurrency implemented in Rust. It demonstrates wallets, ECDSA signatures, UTXO transactions, blocks, single-threaded Proof of Work, TCP gossip, and a local web interface.

This is an educational project, **not production cryptocurrency software**. In particular, the handwritten elliptic-curve implementation uses general-purpose big integers and has not been independently audited or made constant-time.

## Assignment scope

Included:
- Rust implementation.
- BLAKE2s-256 implemented in this repository from RFC 7693.
- ECDSA over secp256k1 implemented in this repository.
- Wallet key generation and address derivation.
- Transactions with multiple inputs and outputs, without scripts.
- UTXO validation, including ownership and double-spend checks.
- Genesis allocation, blocks, and fixed-target Proof of Work.
- Single-threaded CPU mining.
- TCP peer communication and transaction/block gossip.
- Local HTTP web interface.
- Unit and integration tests.

Explicitly excluded:
- Smart contracts and transaction scripts.
- SegWit.
- Merkle trees or Merkle proofs.
- Mining rewards and transaction fees.
- GPU mining and parallel mining.
- Mining pools, staking, tokens, and exchanges.
- Full Bitcoin protocol compatibility.

The only creation of coins is the one-time allocation in the genesis block. Ordinary blocks do not create coins. Every ordinary transaction must conserve value exactly: total inputs equal total outputs.

## Dependencies

No cryptographic crate or Bitcoin client is used. The project implements BLAKE2s-256 and secp256k1/ECDSA itself.

The remaining dependencies are general-purpose utilities:
- `num-bigint`: arbitrary-precision integer arithmetic for the educational curve implementation (its own internal dependencies include `num-traits`).
- `getrandom`: direct access to operating-system-provided cryptographic randomness for private keys and ECDSA nonces (no application-level PRNG).
- `serde` / `serde_json`: data serialization and the small JSON network/RPC protocol.
- `hex`: hexadecimal encoding.
- `clap`: command-line argument parsing.

## Build and test

Requires a Rust toolchain with Cargo.

```sh
cargo test
cargo build --release
```

## First run

The easiest way to build and start the node together with its web interface is the Python launcher (Python 3 and Cargo are required):

```sh
python3 run_webui.py
```

On first run, the launcher builds the Rust backend, creates a genesis wallet, stores its key in `data/genesis-wallet.json` with owner-only permissions on POSIX systems, starts the node, and opens the browser. **Back up that key file securely**: it controls the one-time 1,000,000-unit genesis allocation. The `data/` directory is local node state and must not be committed.

Useful options:

```sh
python3 run_webui.py --port 8100
python3 run_webui.py --data-dir ./node-a --peers 127.0.0.1:8001 --genesis-address YOUR_SHARED_GENESIS_ADDRESS
python3 run_webui.py --no-browser --debug
```

To start a node manually, generate a wallet and securely save its private key:

```sh
cargo run -- create-wallet
cargo run -- start-node --port 8000 --genesis-address YOUR_64_HEX_ADDRESS --data-dir node-a
```

The genesis address must be the same for every node in this network. Keep the corresponding private key; it controls the initial allocation.

Open the local web interface:

```text
http://127.0.0.1:8000/
```

Create another wallet through the UI or CLI. To spend the genesis allocation, read the `privateKey` value from `data/genesis-wallet.json` and use it as the sender key, then mine a block:

```sh
cargo run -- send YOUR_PRIVATE_KEY RECIPIENT_ADDRESS 100 --port 8000
cargo run -- mine --port 8000
cargo run -- balance RECIPIENT_ADDRESS --port 8000
```

Mining does not pay a reward. It confirms the pending transactions.

## Run multiple nodes

Every node must use the same genesis address and allocation parameters. Use separate data directories and different HTTP/gossip ports.

For example, start node B first:

```sh
cargo run -- start-node --port 8100 --genesis-address YOUR_ADDRESS --data-dir node-b --peers 127.0.0.1:8001
```

Then start node A in another terminal:

```sh
cargo run -- start-node --port 8000 --genesis-address YOUR_ADDRESS --data-dir node-a --peers 127.0.0.1:8101
```

Both nodes list the other node as a peer. The initial TCP connection exchanges candidate chains in both directions; later broadcasts use the configured peer addresses.

The HTTP interface listens on `127.0.0.1:<port>`. The TCP gossip listener listens on `127.0.0.1:<port+1>`.

## Web interface

The local web console is organized into five views:

- **Overview:** chain height, pending transaction count, configured peers, proof-of-work difficulty, recent blocks, and a short getting-started flow.
- **Wallet:** create session-only wallets, reveal/copy keys when needed, refresh balances, and send signed transactions.
- **Block explorer:** inspect block metadata and previous-block links.
- **Network:** inspect configured gossip peer endpoints. These are not presented as verified live connections.
- **Mining:** inspect the mempool and mine a block. The interface explicitly explains that mining creates no coins.

Wallets created in the browser keep their private keys only in the current page's JavaScript memory; they are not written to browser storage or sent to any external service. Reloading the page clears the session wallet list. The launcher-generated genesis wallet is the exception: its private key is stored locally in `data/genesis-wallet.json` so the initial allocation remains spendable. The interface uses the node's same-origin JSON-RPC endpoint and requires no external frontend framework or CDN.
Illustrative desktop/mobile UI previews are in [`docs/screenshots/`](docs/screenshots/). Their JSON-RPC data is mocked for presentation; they are not screenshots of a live node.

## Design notes

- BLAKE2s-256 is implemented in `src/hash.rs`; tests include the published empty-string and `abc` vectors.
- ECDSA/secp256k1 is implemented in `src/ecdsa.rs`. Public-key points and private-key scalars are range/curve checked, and signatures use low-S normalization.
- The address is BLAKE2s-256 of the 65-byte uncompressed public key.
- Transaction signing commits to the complete transaction with signature fields blanked. Every input also carries its public key; chain validation checks that its derived address owns the referenced UTXO.
- The block header commits to the ordered serialized transaction list using one BLAKE2s-256 hash. There is no Merkle tree.
- Network difficulty is fixed at 16 leading zero bits and is checked against a node-wide constant, not trusted from the received block.
- Since difficulty is fixed, chain selection compares chain length (equivalent to cumulative work). Equal-length valid chains use the lexicographically smaller tip hash as a deterministic tie-break.
- The node revalidates complete candidate chains from genesis before adopting them.
- The mempool validates incoming transactions against the current UTXO set and rejects duplicate or conflicting pending spends.
- Existing chain files that cannot be parsed or validated are not silently replaced with a new genesis chain. Back up and explicitly remove an obsolete data directory if you intentionally want to start over after a format change.

## Security limitations

This implementation is intentionally small. It does not provide production-grade peer authentication, encrypted transport, persistent encrypted wallets, constant-time big-number arithmetic, dynamic difficulty adjustment, or a full adversarial consensus protocol. Do not use real funds or expose nodes to untrusted networks.

## Videos

Both videos are intended to demonstrate the current source design: genesis-only issuance, no mining rewards or transaction fees, BLAKE2s-256, and fixed-difficulty proof-of-work.

- `demo_video/toybit_demo.mp4` — terminal walkthrough of wallet creation, transaction submission, mining, and balances.
- `demo_video/toybit_architecture.mp4` — overview of the project architecture and transaction/block flow.

The recordings are demonstrations, not substitutes for running the test suite against the current source.
