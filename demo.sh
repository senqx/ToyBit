#!/usr/bin/env bash
set -euo pipefail

# Minimal local demonstration. Generate the genesis wallet once, then pass
# its address to every node in this network. Keep its private key offline.
PORT="${PORT:-8000}"
DATA_DIR="${DATA_DIR:-node-a}"
GENESIS_ADDRESS="${GENESIS_ADDRESS:?Set GENESIS_ADDRESS to a 64-character wallet address}"

cargo run -- start-node --port "$PORT" --genesis-address "$GENESIS_ADDRESS" --data-dir "$DATA_DIR"
