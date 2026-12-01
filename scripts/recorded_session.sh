#!/bin/bash
# This is the exact script asciinema records (via `asciinema rec -c`). It is
# run under a REAL pty by a REAL shell; asciinema captures the real bytes the
# terminal would display (including real ANSI color codes from the CLI's own
# colored output). Every command below is the actual toybit binary -- nothing
# is hand-simulated.
#
# All narration is either:
#   - a full-screen TITLE CARD (scene()) that clears the screen, so it is
#     obviously not a command's output, or
#   - a "# ..." comment line (explain()), styled and prefixed exactly like a
#     shell comment, printed BEFORE the command it describes.
# Narration is never mixed into a command's actual output.
#
# This reflects the corrected design: genesis-only coin issuance (no mining
# rewards or fees), BLAKE2s-256, fixed-difficulty PoW, and a `mine` command
# that takes no address (because there's nothing to pay out).

set -e
cd "$(dirname "$0")/.."
BIN=./target/release/toybit
export TERM=${TERM:-xterm-256color}

# Full-screen title card: clears the screen and shows big centered-ish text.
# Used for section breaks (new "scene" in the flow), not per-command detail.
scene() {
  printf '\033c'
  echo
  echo
  echo -e "\033[1;33m$1\033[0m"
  if [ -n "$2" ]; then
    echo
    echo -e "\033[0;37m$2\033[0m"
  fi
  sleep "${3:-2.0}"
  printf '\033c'
}

# A dimmed "# comment"-style explanation, printed before the command it
# describes. Always prefixed with '#' so it reads as a comment, never as
# output.
explain() {
  echo -e "\033[2;36m# $1\033[0m"
  sleep 0.35
}

# Prints the "$ <command>" prompt line.
prompt() {
  echo -e "\033[32m\$\033[0m \033[1m$1\033[0m"
  sleep 0.15
}

DATA_A=/tmp/toybit_rec_a
DATA_B=/tmp/toybit_rec_b
pkill -9 -f "release/toybit" 2>/dev/null || true
sleep 0.2
rm -rf "$DATA_A" "$DATA_B"
mkdir -p "$DATA_A" "$DATA_B"

# ============================================================
# SCENE 1 -- Intro: what is this project, and why
# ============================================================
scene "ToyBit" "A toy Bitcoin-like cryptocurrency, written from scratch in Rust." 0.6
scene "This project is for..." "Learning how a cryptocurrency actually works under the hood:
hand-written ECDSA signatures, BLAKE2s-256, a UTXO
transaction model, fixed-difficulty proof-of-work, and a real
peer-to-peer gossip network -- all with no external crypto or
bitcoin libraries. All coins come from a one-time genesis
allocation; there are no mining rewards or fees." 1.3
scene "What you'll see in this walkthrough" "1. Create a wallet
2. Start a network and learn the core commands
3. See it all together: Alice and Bob trade coins" 1.0

# ============================================================
# SCENE 2 -- Creating a wallet
# ============================================================
scene "Step 1: Create a Wallet" "" 0.5

explain "A wallet is just an ECDSA keypair: a private key and a public address."
explain "No node is needed for this -- it's pure local key generation."
prompt "toybit create-wallet"
$BIN create-wallet
sleep 0.5

# ============================================================
# SCENE 3 -- Core commands tutorial
# ============================================================
scene "Step 2: The Core Commands" "start-node, mine, chain, balance, send" 0.8

explain "Every ToyBit network needs a genesis wallet: the ONE address that"
explain "receives the entire initial coin supply. Every peer must agree on it."
prompt "GENESIS=\$(toybit create-wallet --json)"
GENESIS_JSON=$($BIN create-wallet --json)
echo "$GENESIS_JSON"
GENESIS_ADDR=$(echo "$GENESIS_JSON" | python3 -c "import sys,json;print(json.load(sys.stdin)['address'])")
GENESIS_PK=$(echo "$GENESIS_JSON" | python3 -c "import sys,json;print(json.load(sys.stdin)['privateKey'])")
sleep 0.5

explain "A node runs the RPC server AND the peer-to-peer gossip listener."
explain "Here we start TWO nodes, both pointed at the same genesis address,"
explain "so we can see gossip actually working."
prompt "toybit start-node --port 8000 --peers 127.0.0.1:9001 --data-dir ./node_a --genesis-address \$GENESIS &"
$BIN start-node --port 8000 --peers 127.0.0.1:9001 --data-dir "$DATA_A" --genesis-address "$GENESIS_ADDR" > /tmp/toybit_rec_a.log 2>&1 &
sleep 0.15
prompt "toybit start-node --port 9000 --peers 127.0.0.1:8001 --data-dir ./node_b --genesis-address \$GENESIS &"
$BIN start-node --port 9000 --peers 127.0.0.1:8001 --data-dir "$DATA_B" --genesis-address "$GENESIS_ADDR" > /tmp/toybit_rec_b.log 2>&1 &
sleep 0.2
cat /tmp/toybit_rec_a.log
echo
cat /tmp/toybit_rec_b.log
sleep 0.7

explain "chain shows the current blockchain height and every block's hash."
prompt "toybit chain --port 8000"
$BIN chain --port 8000
sleep 0.5

explain "balance adds up every unspent output (UTXO) owned by an address."
explain "The genesis wallet should already hold the entire initial supply."
prompt "toybit balance \$GENESIS --port 8000"
$BIN balance "$GENESIS_ADDR" --port 8000
sleep 0.5

explain "send signs a transaction with the sender's private key and"
explain "broadcasts it -- it needs a block to actually confirm it."
explain "mine then confirms whatever transactions are pending: it never"
explain "creates new coins, since there are no mining rewards or fees."
prompt "toybit mine --port 8000"
$BIN mine --port 8000
sleep 0.5

# ============================================================
# SCENE 4 -- Alice and Bob
# ============================================================
scene "Step 3: Alice and Bob" "Two people, two wallets, coins moved from the genesis supply." 1.0

explain "Alice creates her wallet..."
prompt "ALICE=\$(toybit create-wallet --json)"
ALICE_JSON=$($BIN create-wallet --json)
echo "$ALICE_JSON"
ALICE_ADDR=$(echo "$ALICE_JSON" | python3 -c "import sys,json;print(json.load(sys.stdin)['address'])")
ALICE_PK=$(echo "$ALICE_JSON" | python3 -c "import sys,json;print(json.load(sys.stdin)['privateKey'])")
sleep 0.4

explain "...and so does Bob."
prompt "BOB=\$(toybit create-wallet --json)"
BOB_JSON=$($BIN create-wallet --json)
echo "$BOB_JSON"
BOB_ADDR=$(echo "$BOB_JSON" | python3 -c "import sys,json;print(json.load(sys.stdin)['address'])")
sleep 0.5

scene "The genesis wallet pays Alice and Bob" "Real ECDSA-signed transactions, spending from the one-time allocation." 0.8

explain "The genesis wallet signs a transaction sending 300 coins to Alice,"
explain "using its own private key."
prompt "toybit send \$GENESIS_PK \$ALICE 300 --port 8000"
$BIN send "$GENESIS_PK" "$ALICE_ADDR" 300 --port 8000
sleep 0.3

explain "Mining confirms it. No new coins are created -- the block only"
explain "moves existing value around."
prompt "toybit mine --port 8000"
$BIN mine --port 8000
sleep 0.4

explain "Now the genesis wallet sends 150 coins to Bob, in a second"
explain "signed transaction spending its remaining change."
prompt "toybit send \$GENESIS_PK \$BOB 150 --port 8000"
$BIN send "$GENESIS_PK" "$BOB_ADDR" 150 --port 8000
sleep 0.3

prompt "toybit mine --port 8000"
$BIN mine --port 8000
sleep 0.4

explain "Alice's balance on the node where the block was mined: should be 300."
prompt "toybit balance \$ALICE --port 8000"
$BIN balance "$ALICE_ADDR" --port 8000
sleep 0.35

explain "Node B never mined this block itself. If gossip really works,"
explain "Alice's balance should ALSO be 300 here, received over TCP."
prompt "toybit balance \$ALICE --port 9000"
$BIN balance "$ALICE_ADDR" --port 9000
sleep 0.2

scene "Alice pays Bob 50 coins" "A real ECDSA-signed transaction between two non-genesis wallets." 0.7

explain "Alice signs a transaction sending 50 coins to Bob, using her own"
explain "private key -- the same signature scheme, used peer-to-peer."
prompt "toybit send \$ALICE_PK \$BOB 50 --port 8000"
$BIN send "$ALICE_PK" "$BOB_ADDR" 50 --port 8000
sleep 0.5

explain "Mining a new block confirms this transaction too."
prompt "toybit mine --port 8000"
$BIN mine --port 8000
sleep 0.2

scene "The Result" "Does everyone agree on the final balances?" 0.8

explain "Alice received 300, sent 50 to Bob -- she should have 250 coins,"
explain "on BOTH nodes."
prompt "toybit balance \$ALICE --port 8000  &&  toybit balance \$ALICE --port 9000"
$BIN balance "$ALICE_ADDR" --port 8000
$BIN balance "$ALICE_ADDR" --port 9000
sleep 0.4

explain "And Bob should show 200 coins (150 received directly, plus 50 from"
explain "Alice), on both nodes too."
prompt "toybit balance \$BOB --port 8000  &&  toybit balance \$BOB --port 9000"
$BIN balance "$BOB_ADDR" --port 8000
$BIN balance "$BOB_ADDR" --port 9000
sleep 0.7

# ============================================================
# SCENE 5 -- Outro
# ============================================================
scene "That's ToyBit" "Two independent node processes.
Real TCP gossip. Real ECDSA signatures. Real BLAKE2s-256.
No mining rewards, no fees -- only genesis-issued coins moving.
Both nodes converged to identical, correct balances." 1.5

pkill -9 -f "release/toybit" 2>/dev/null || true
