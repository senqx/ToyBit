# Review fixes applied

This file records the corrections made after the source review.

## Applied in priority order

1. **UTXO ownership:** every input public key is now hashed and compared with the referenced UTXO's owner address. Added a regression test in which Mallory signs a valid transaction attempting to spend Alice's output; it must be rejected.
2. **Hashing:** replaced the non-standard toy compression function with a direct BLAKE2s-256 implementation based on RFC 7693. Added known-answer tests for the empty message, `abc`, and 64-/65-byte block-boundary inputs.
3. **Issuance and consensus:** removed normal mining rewards and transaction fees. The genesis allocation is the only coin creation. Normal transactions require exact input/output value equality. All blocks must use the fixed network difficulty (16 leading zero bits).
4. **ECDSA input validation:** private keys must be 32-byte scalars in `[1,n-1]`; public keys must be valid uncompressed secp256k1 points; signatures must have valid scalar ranges and canonical low-S form. Random scalars come directly from the operating system through `getrandom`.
5. **Mempool and gossip:** incoming transactions are validated against the current UTXO set and checked for pending conflicts before admission. Chain and mempool locks are acquired together for admission to avoid a validation/admission race. Pending transactions are revalidated after block/chain updates.
6. **Chain selection:** complete candidate chains are revalidated from genesis. Nodes reject a different genesis, choose the longer chain at fixed difficulty, and use the lexicographically smaller tip hash as an equal-work tie-break. Initial peer synchronization is bidirectional.
7. **Web interface:** the node serves the embedded UI at `/` and `/web/index.html`. The UI is now a responsive, dark developer console with Overview, Wallet, Block explorer, Network, and Mining views. It uses structured summaries instead of raw JSON, keeps session wallet keys in page memory only, clearly distinguishes configured peers from live connectivity, and explains that mining creates no coins. Added `status`, `blocks`, and `mempool` read-only RPC methods to support the dashboard.
8. **Persistence:** startup distinguishes a missing chain file from an existing invalid/incompatible file. It refuses to silently reset an existing chain. Saves use a temporary file followed by rename.
9. **Tests and documentation:** added core-flow and three-node gossip integration tests; updated README/API docs and refreshed the UI documentation. The terminal and architecture videos are retained as demonstrations of the current design.

## Important data migration note

The transaction and block-header formats changed (BLAKE2s hashes, `tx_commitment`, genesis-allocation field). Existing `chain.json` files from the earlier implementation are incompatible and will be rejected. Back them up before intentionally starting a fresh node with a new data directory.

## Verification status

- JavaScript syntax checks passed with `node --check` for the web page and embedded template.
- HTML parser checks passed for the embedded template. The checked-in generated `web/index.html` duplicate was removed.
- Browser preview checks were performed with Chromium using mocked JSON-RPC responses; desktop and mobile layouts rendered and navigation/actions were exercised. This does not replace testing against a running Rust node.
- Python helper scripts, including `run_webui.py`, passed `py_compile`.
- Shell scripts passed `bash -n`.
- Cargo.toml and Cargo.lock parsed as TOML, and the lockfile root dependencies match Cargo.toml.
- **Rust compilation and `cargo test` were not run:** Cargo/Rust are not installed in the editing environment. Run `cargo test` and `cargo build --release` on a machine with the Rust toolchain before treating the corrections as verified.

## Security caveat

This remains an educational implementation. In particular, `num-bigint` arithmetic is not constant-time, peer connections are unauthenticated and unencrypted, and the consensus model is intentionally simplified. Do not use real funds or expose it to untrusted networks.

## Launcher and final review pass

- Added `run_webui.py` as the single-command local launcher. It builds the Rust node, initializes and securely stores a genesis wallet on first run, starts the actual Rust HTTP/RPC + TCP gossip backend, waits for HTTP readiness, and optionally opens the browser. It does not duplicate blockchain logic in Python.
- Added local node state and genesis-key files to `.gitignore`.
- Removed the redundant generated `web/index.html` artifact and its startup write operation; the embedded HTML template is the single source of truth.
- `Blockchain::from_blocks` now rejects an empty persisted/candidate chain rather than accepting a chain without genesis. Added a regression test.
- The node now rejects RPC port 65535 because its peer listener requires `port + 1`.
- RPC mining now delegates to the shared `Miner` implementation instead of maintaining a second proof-of-work loop.
- Rust build/test execution remains unverified in this environment because Cargo and rustc are unavailable. The new Rust changes must be compiled and tested with a local Rust toolchain before release.
