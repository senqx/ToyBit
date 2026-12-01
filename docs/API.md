# ToyBit Node API

The node exposes a small HTTP JSON-RPC interface on `127.0.0.1:<port>` and a separate TCP gossip listener on `127.0.0.1:<port+1>`.

Requests use JSON-RPC-like objects:

```json
{"jsonrpc":"2.0","method":"chain","params":[],"id":1}
```

## Methods

### `create-wallet`

Parameters: none.

Returns a newly generated address and private key. The private key is shown only to the local caller and must be kept secret.

### `balance`

Parameters: `[address]`.

Returns the sum of unspent outputs controlled by the address.

### `chain`

Parameters: none.

Returns the current chain height and block hashes. This compact response is retained for the CLI.

### `status`

Parameters: none.

Returns the local chain height, tip hash, fixed proof-of-work difficulty, configured peer addresses, and current mempool count. Peer addresses are configuration data; this method does not claim that every peer is currently reachable.

### `blocks`

Parameters: none.

Returns block metadata, newest first: height, block hash, previous-block hash, timestamp, difficulty, nonce, transaction commitment, and transaction count. Each block also includes a compact transaction summary (hash, genesis-allocation flag, input count, and output amounts/recipients), not signatures or public keys.

### `mempool`

Parameters: none.

Returns pending transaction summaries: transaction hash, input count, and output amounts/recipient addresses.

### `send`

Parameters: `[sender_private_key_hex, recipient_address_hex, amount]`.

Creates and signs a UTXO transaction, validates ownership and value conservation, and admits it to the mempool if it does not conflict with another pending transaction.

### `mine`

Parameters: none.

Mines a block containing the current valid pending transactions. Mining creates no reward and no new coins. The genesis allocation is the only issuance.

## TCP gossip messages

The peer protocol uses newline-delimited JSON messages. Supported message types are:

- `block`: announce a newly mined block.
- `tx`: announce a transaction.
- `sync_request`: request chain synchronization.
- `sync_response`: provide a complete candidate chain for validation and chain selection.

The receiver validates transactions against its UTXO set before admitting them to its mempool. Candidate chains are revalidated from genesis before adoption.

## HTTP routes

- `GET /` and `GET /web/index.html`: serve the local web interface.
- `POST /`: accept a JSON-RPC request.
- `OPTIONS /`: return an empty 204 response; cross-origin access is not enabled.

The HTTP listener binds to localhost. The TCP gossip listener is separate.
