use toybit::{Wallet, Blockchain, Transaction, TransactionInput, TransactionOutput};
use toybit::network::PeerNetwork;
use toybit::chain::NETWORK_DIFFICULTY_BITS;
use toybit::miner::Miner;
use toybit::ecdsa::{sign, Signature};
use clap::{Parser, Subcommand};
use std::sync::{Arc, Mutex};
use std::net::{TcpListener, TcpStream};
use std::io::{BufRead, BufReader, Read, Write};
use std::thread;
use std::time::Duration;
use std::collections::VecDeque;
use serde_json::{json, Value};
use std::process::ExitCode;

type ChainRef = Arc<Mutex<Blockchain>>;

/// Default RPC port used by client subcommands (balance/chain/mine/send)
/// when --port isn't given. Matches start-node's own default.
const DEFAULT_PORT: u16 = 8000;

#[derive(Parser)]
#[command(
    name = "toybit",
    version,
    about = "A toy Bitcoin-like cryptocurrency -- wallets, mining, and a real P2P gossip network.",
    long_about = "ToyBit is an educational, from-scratch implementation of a Bitcoin-like \
cryptocurrency: hand-written ECDSA and BLAKE2s-256, UTXO transactions, \
single-threaded CPU proof-of-work mining, and a real TCP gossip protocol between nodes.\n\n\
Typical flow:\n  \
1. toybit create-wallet            (do this twice, once per 'user')\n  \
2. toybit start-node                (in its own terminal; leave it running)\n  \
3. toybit mine                      (mine a block containing pending transactions)\n  \
4. toybit send <key> <addr> <amt>   (send coins to someone else)\n  \
5. toybit mine                      (confirm the pending transaction)\n  \
6. toybit balance <address>         (check the result)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Generate a new wallet (ECDSA keypair + address). Does not require a running node.
    CreateWallet {
        /// Print the result as machine-readable JSON instead of human-readable text.
        #[arg(long)]
        json: bool,
    },

    /// Start a node: runs the JSON-RPC server, the TCP gossip listener, and mining support.
    StartNode {
        /// Port for the JSON-RPC HTTP server. The gossip (peer-to-peer) listener
        /// always binds to this port + 1.
        #[arg(long, default_value_t = DEFAULT_PORT)]
        port: u16,

        /// Comma-separated list of peer GOSSIP addresses to connect to, e.g.
        /// 127.0.0.1:9001,127.0.0.1:9101 (not their RPC ports).
        #[arg(long, value_delimiter = ',')]
        peers: Vec<String>,

        /// Directory to persist the blockchain (chain.json) in, and to load
        /// a previous chain from on startup.
        #[arg(long, default_value = "data")]
        data_dir: String,

        /// Address receiving the one-time genesis allocation when initializing
        /// a new chain. Every node in the same network must use the same address.
        #[arg(long)]
        genesis_address: Option<String>,
    },

    /// Check the coin balance of an address on a running node.
    Balance {
        /// The address to look up (64 hex characters).
        address: String,

        /// RPC port of the node to query.
        #[arg(long, default_value_t = DEFAULT_PORT)]
        port: u16,

        /// Print the result as machine-readable JSON.
        #[arg(long)]
        json: bool,
    },

    /// Show the blockchain's current height and block hashes.
    Chain {
        /// RPC port of the node to query.
        #[arg(long, default_value_t = DEFAULT_PORT)]
        port: u16,

        /// Print the result as machine-readable JSON.
        #[arg(long)]
        json: bool,
    },

    /// Mine a new block containing validated pending transactions.
    /// No mining reward is created. Mining uses one CPU thread.
    Mine {
        /// RPC port of the node to mine on.
        #[arg(long, default_value_t = DEFAULT_PORT)]
        port: u16,

        /// Print the result as machine-readable JSON.
        #[arg(long)]
        json: bool,
    },

    /// Sign and broadcast a transaction moving coins from one address to another.
    /// The transaction is queued in the node's mempool; run `mine` afterward to confirm it.
    Send {
        /// Hex-encoded private key of the sender (64 hex characters).
        from_private_key: String,

        /// Recipient's address (64 hex characters).
        to_address: String,

        /// Amount to send (must be a positive integer).
        amount: u64,

        /// RPC port of the node to send through.
        #[arg(long, default_value_t = DEFAULT_PORT)]
        port: u16,

        /// Print the result as machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
}

// ---------------------------------------------------------------------------
// Small CLI UX helpers: color (respecting NO_COLOR / non-tty), hex validation,
// and a minimal hand-rolled HTTP/JSON-RPC client (consistent with the
// hand-rolled HTTP server in this project -- no reqwest/hyper dependency).
// ---------------------------------------------------------------------------

fn color_enabled() -> bool {
    use std::io::IsTerminal;
    std::env::var_os("NO_COLOR").is_none() && std::io::stdout().is_terminal()
}

fn paint(code: &str, text: &str) -> String {
    if color_enabled() {
        format!("\x1b[{}m{}\x1b[0m", code, text)
    } else {
        text.to_string()
    }
}

fn green(s: &str) -> String { paint("32", s) }
fn red(s: &str) -> String { paint("31", s) }
fn yellow(s: &str) -> String { paint("33", s) }
fn bold(s: &str) -> String { paint("1", s) }
fn dim(s: &str) -> String { paint("2", s) }

/// A 64-character lowercase/uppercase hex string (addresses and private keys
/// in this project are both 32-byte values encoded as hex).
fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn validate_address(s: &str) -> Result<(), String> {
    if is_hex64(s) {
        Ok(())
    } else {
        Err(format!(
            "'{}' doesn't look like a valid address (expected 64 hex characters, got {}).",
            s, s.len()
        ))
    }
}

fn validate_private_key(s: &str) -> Result<(), String> {
    if is_hex64(s) {
        Ok(())
    } else {
        Err(format!(
            "'{}' doesn't look like a valid private key (expected 64 hex characters, got {}). \
Did you paste the address instead of the private key?",
            s, s.len()
        ))
    }
}

#[derive(Debug)]
enum RpcError {
    ConnectionFailed(u16, std::io::Error),
    Io(std::io::Error),
    BadResponse(String),
    RpcLevelError(Value),
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RpcError::ConnectionFailed(port, e) => write!(
                f,
                "Could not connect to a ToyBit node on port {port} ({e}).\n\
Is a node running? Start one with:\n    {}",
                bold(&format!("toybit start-node --port {port}"))
            ),
            RpcError::Io(e) => write!(f, "Network error talking to the node: {e}"),
            RpcError::BadResponse(s) => write!(f, "Node sent back a response this CLI couldn't parse: {s}"),
            RpcError::RpcLevelError(v) => write!(f, "Node reported an error: {v}"),
        }
    }
}

/// Minimal JSON-RPC-over-HTTP client, hand-rolled to match the equally
/// hand-rolled server in cmd_start_node/handle_client below -- deliberately
/// no HTTP client crate, consistent with the rest of this project's "no
/// unnecessary heavyweight dependencies" approach.
fn rpc_call(port: u16, method: &str, params: Value) -> Result<Value, RpcError> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|e| RpcError::ConnectionFailed(port, e))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(120)))
        .map_err(RpcError::Io)?;
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .map_err(RpcError::Io)?;

    let body = json!({"jsonrpc": "2.0", "method": method, "params": params, "id": 1}).to_string();
    let request = format!(
        "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream.write_all(request.as_bytes()).map_err(RpcError::Io)?;

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(RpcError::Io)?;
    let raw = String::from_utf8_lossy(&raw);

    let body_start = raw
        .find("\r\n\r\n")
        .ok_or_else(|| RpcError::BadResponse(raw.to_string()))?;
    let json_body = &raw[body_start + 4..];

    let parsed: Value = serde_json::from_str(json_body)
        .map_err(|_| RpcError::BadResponse(json_body.to_string()))?;

    if let Some(err) = parsed.get("error") {
        return Err(RpcError::RpcLevelError(err.clone()));
    }
    Ok(parsed.get("result").cloned().unwrap_or(Value::Null))
}

fn print_json_or(json_mode: bool, value: &Value, human: impl FnOnce(&Value)) {
    if json_mode {
        println!("{}", serde_json::to_string_pretty(value).unwrap_or_default());
    } else {
        human(value);
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    match cli.command {
        Commands::CreateWallet { json } => cmd_create_wallet(json),
        Commands::StartNode { port, peers, data_dir, genesis_address } => {
            cmd_start_node(port, peers, data_dir, genesis_address);
            ExitCode::SUCCESS
        }
        Commands::Balance { address, port, json } => cmd_balance(&address, port, json),
        Commands::Chain { port, json } => cmd_chain(port, json),
        Commands::Mine { port, json } => cmd_mine(port, json),
        Commands::Send { from_private_key, to_address, amount, port, json } => {
            cmd_send(&from_private_key, &to_address, amount, port, json)
        }
    }
}

fn cmd_create_wallet(json: bool) -> ExitCode {
    let wallet = Wallet::new();
    let address = wallet.address();
    let private_key = wallet.private_key_hex();

    print_json_or(
        json,
        &json!({"address": address, "privateKey": private_key}),
        |_| {
            println!("{}", bold("New wallet created:"));
            println!("  {} {}", dim("Address:"), green(&address));
            println!("  {} {}", dim("Private Key:"), yellow(&private_key));
            println!();
            println!(
                "{}",
                dim("Keep the private key secret -- it's needed to spend from this address.")
            );
        },
    );
    ExitCode::SUCCESS
}

fn cmd_balance(address: &str, port: u16, json: bool) -> ExitCode {
    if let Err(e) = validate_address(address) {
        eprintln!("{} {}", red("error:"), e);
        return ExitCode::FAILURE;
    }
    match rpc_call(port, "balance", json!([address])) {
        Ok(result) => {
            print_json_or(json, &result, |v| {
                let amount = v.as_u64().unwrap_or(0);
                println!("{} {}", bold("Balance:"), green(&amount.to_string()));
            });
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{} {}", red("error:"), e);
            ExitCode::FAILURE
        }
    }
}

fn cmd_chain(port: u16, json: bool) -> ExitCode {
    match rpc_call(port, "chain", json!([])) {
        Ok(result) => {
            print_json_or(json, &result, |v| {
                let height = v.get("height").and_then(|h| h.as_u64()).unwrap_or(0);
                println!("{} {}", bold("Height:"), green(&height.to_string()));
                if let Some(blocks) = v.get("blocks").and_then(|b| b.as_array()) {
                    for block in blocks {
                        let index = block.get("index").and_then(|i| i.as_u64()).unwrap_or(0);
                        let hash = block.get("hash").and_then(|h| h.as_str()).unwrap_or("?");
                        println!("  {} {}", dim(&format!("[{index}]")), hash);
                    }
                }
            });
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{} {}", red("error:"), e);
            ExitCode::FAILURE
        }
    }
}

fn cmd_mine(port: u16, json: bool) -> ExitCode {
    if !json { eprintln!("{}", dim("Mining (single-threaded CPU proof-of-work)...")); }
    match rpc_call(port, "mine", json!([])) {
        Ok(result) => {
            if let Some(err_msg) = result.get("error").and_then(|e| e.as_str()) {
                eprintln!("{} {}", red("error:"), err_msg);
                return ExitCode::FAILURE;
            }
            print_json_or(json, &result, |v| {
                let hash = v.get("hash").and_then(|h| h.as_str()).unwrap_or("?");
                println!("{} block mined and added to the chain.", green("Success:"));
                println!("  {} {}", dim("Hash:"), hash);
            });
            ExitCode::SUCCESS
        }
        Err(e) => { eprintln!("{} {}", red("error:"), e); ExitCode::FAILURE }
    }
}

fn cmd_send(from_private_key: &str, to_address: &str, amount: u64, port: u16, json: bool) -> ExitCode {
    if let Err(e) = validate_private_key(from_private_key) {
        eprintln!("{} {}", red("error:"), e);
        return ExitCode::FAILURE;
    }
    if let Err(e) = validate_address(to_address) {
        eprintln!("{} {}", red("error:"), e);
        return ExitCode::FAILURE;
    }
    if amount == 0 {
        eprintln!("{} amount must be greater than zero.", red("error:"));
        return ExitCode::FAILURE;
    }

    match rpc_call(port, "send", json!([from_private_key, to_address, amount])) {
        Ok(result) => {
            if let Some(err_msg) = result.get("error").and_then(|e| e.as_str()) {
                eprintln!("{} {}", red("error:"), err_msg);
                return ExitCode::FAILURE;
            }
            print_json_or(json, &result, |v| {
                let hash = v.get("hash").and_then(|h| h.as_str()).unwrap_or("?");
                println!(
                    "{} queued transaction sending {} to {}.",
                    green("Success:"),
                    bold(&amount.to_string()),
                    to_address
                );
                println!("  {} {}", dim("Tx hash:"), hash);
                println!(
                    "  {}",
                    dim("Not confirmed yet -- run `toybit mine` to include it in a block.")
                );
            });
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{} {}", red("error:"), e);
            ExitCode::FAILURE
        }
    }
}
fn cmd_start_node(port: u16, peer_addrs: Vec<String>, data_dir: String, genesis_address: Option<String>) {
    if port == u16::MAX {
        eprintln!("{} RPC port 65535 cannot be used because the gossip listener uses port + 1.", red("error:"));
        std::process::exit(2);
    }
    // Try to load a previously persisted chain for this data directory;
    // fall back to a brand-new chain with a fresh genesis block if there's
    // no save file yet (or it fails validation).
    let chain = match toybit::persistence::load_chain_checked(&data_dir) {
        Ok(Some(bc)) => {
            println!("Loaded persisted chain (height {}) from {}", bc.get_height(), data_dir);
            Arc::new(Mutex::new(bc))
        }
        Ok(None) => {
            let address = match genesis_address {
                Some(address) if validate_address(&address).is_ok() => address,
                _ => {
                    eprintln!("{} A new node needs --genesis-address <64-hex-address>. Generate a wallet first, then use the same genesis address for every node in this network.", red("error:"));
                    std::process::exit(2);
                }
            };
            let mut bc = Blockchain::new();
            if let Err(error) = bc.add_genesis(&address, 1_000_000) {
                eprintln!("{} Could not initialize genesis: {}", red("error:"), error);
                std::process::exit(2);
            }
            toybit::persistence::save_chain(&data_dir, &bc);
            Arc::new(Mutex::new(bc))
        }
        Err(error) => {
            eprintln!("{} {}. Back up or explicitly remove the incompatible/corrupt chain file; refusing to reset it automatically.", red("error:"), error);
            std::process::exit(2);
        }
    };
    let mempool = Arc::new(Mutex::new(VecDeque::<Transaction>::new()));

    // Share one mempool between RPC and incoming gossip transactions.
    // Create peer network (persists the chain to disk whenever gossip updates it).
    let network = PeerNetwork::with_data_dir_and_mempool(
        Arc::clone(&chain), data_dir.clone(), Arc::clone(&mempool)
    );

    // Add configured peers
    for peer in peer_addrs {
        network.add_peer(peer);
    }
    
    // Start listener thread for incoming peer connections
    network.start_listener(port + 1);
    
    // Connect to peers
    if !network.peers.lock().unwrap().is_empty() {
        network.connect_to_peers();
    }
    
    // Create a shared reference to the network for the RPC handler
    let network_arc = Arc::new(network);
    
    // Setup RPC server
    let listener = match TcpListener::bind(format!("127.0.0.1:{}", port)) {
        Ok(l) => {
            println!("{} ToyBit node running on 127.0.0.1:{}", green("\u{2713}"), port);
            println!("  {} gossip (peer-to-peer) on 127.0.0.1:{}", dim("-"), port + 1);
            println!("  {} web UI at http://127.0.0.1:{}/", dim("-"), port);
            println!();
            println!("In another terminal, try:");
            println!("  {}", bold("toybit create-wallet"));
            println!("  {}", bold(&format!("toybit mine --port {port}")));
            println!("  {}", bold(&format!("toybit balance <address> --port {port}")));
            println!();
            eprintln!("{}", dim("Waiting for RPC connections... (Ctrl+C to stop)"));
            l
        }
        Err(e) => {
            eprintln!("{} failed to bind to port {}: {}", red("error:"), port, e);
            eprintln!(
                "{}",
                dim("Is another ToyBit node (or something else) already using this port? Try --port <a different number>.")
            );
            std::process::exit(1);
        }
    };

    for stream_result in listener.incoming() {
        match stream_result {
            Ok(stream) => {
                let chain_clone = Arc::clone(&chain);
                let network_clone = Arc::clone(&network_arc);
                let mempool_clone = Arc::clone(&mempool);
                let data_dir_clone = data_dir.clone();
                thread::spawn(move || {
                    if let Err(e) = handle_client(stream, chain_clone, network_clone, mempool_clone, data_dir_clone, port) {
                        eprintln!("Error handling client: {}", e);
                    }
                });
            }
            Err(e) => eprintln!("Connection error: {}", e),
        }
    }
}

fn handle_client(
    mut stream: std::net::TcpStream,
    chain: ChainRef,
    network: Arc<PeerNetwork>,
    mempool: Arc<Mutex<VecDeque<Transaction>>>,
    data_dir: String,
    port: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    const MAX_HTTP_BODY: usize = 1024 * 1024;

    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 { return Ok(()); }

    let mut content_length = 0usize;
    let mut header_bytes = request_line.len();
    loop {
        let mut line = String::new();
        let count = reader.read_line(&mut line)?;
        if count == 0 { return Ok(()); }
        header_bytes += count;
        if header_bytes > 16 * 1024 { return Err("HTTP headers too large".into()); }
        if line == "\r\n" || line == "\n" { break; }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse::<usize>()?;
            }
        }
    }

    if content_length > MAX_HTTP_BODY { return Err("HTTP request body too large".into()); }
    let method_path: Vec<&str> = request_line.split_whitespace().collect();
    let method = method_path.first().copied().unwrap_or("");
    let path = method_path.get(1).copied().unwrap_or("");

    if method == "OPTIONS" {
        stream.write_all(b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    }
    if method == "GET" && (path == "/" || path == "/web/index.html") {
        let html = include_str!("assets/webui_template.html")
            .replace("__PORT__", &port.to_string())
            .into_bytes();
        let header = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", html.len());
        stream.write_all(header.as_bytes())?;
        stream.write_all(&html)?;
        return Ok(());
    }
    if method == "GET" {
        let body = b"Not Found";
        let header = format!("HTTP/1.1 404 Not Found\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        stream.write_all(header.as_bytes())?;
        stream.write_all(body)?;
        return Ok(());
    }
    if method != "POST" {
        stream.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    }

    let mut body = vec![0u8; content_length];
    reader.read_exact(&mut body)?;
    let response = match serde_json::from_slice::<Value>(&body) {
        Ok(json_req) => handle_json_rpc_request(json_req, &chain, &network, &mempool, &data_dir),
        Err(_) => serde_json::to_string(&json!({
            "jsonrpc": "2.0",
            "error": {"code": -32700, "message": "Parse error"},
            "id": Value::Null
        }))?,
    };
    let http_response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        response.len(), response
    );
    stream.write_all(http_response.as_bytes())?;
    Ok(())
}

fn handle_json_rpc_request(req: Value, chain: &ChainRef, network: &Arc<PeerNetwork>, mempool: &Arc<Mutex<VecDeque<Transaction>>>, data_dir: &str) -> String {
    if let Some(method) = req.get("method").and_then(|v| v.as_str()) {
        let params = req.get("params").cloned().unwrap_or(Value::Array(vec![]));
        let id = req.get("id").cloned();

        let result = match method {
            "status" => {
                let bc = chain.lock().unwrap();
                let peers = network.peers.lock().unwrap().clone();
                let pending = mempool.lock().unwrap().len();
                let tip = bc.get_tip_hash().as_hex();
                Some(json!({
                    "height": bc.get_height(),
                    "tip_hash": tip,
                    "difficulty_bits": NETWORK_DIFFICULTY_BITS,
                    "peer_count": peers.len(),
                    "peers": peers,
                    "mempool_count": pending
                }))
            }
            "blocks" => {
                let bc = chain.lock().unwrap();
                Some(json!(bc.blocks.iter().enumerate().rev().map(|(index, block)| json!({
                    "height": index,
                    "hash": block.hash().as_hex(),
                    "previous_hash": block.header.prev_block_hash.as_hex(),
                    "timestamp": block.header.timestamp,
                    "difficulty_bits": block.header.difficulty,
                    "nonce": block.header.nonce,
                    "tx_commitment": block.header.tx_commitment.as_hex(),
                    "transaction_count": block.transactions.len(),
                    "transactions": block.transactions.iter().map(|tx| json!({
                        "hash": tx.hash().as_hex(),
                        "is_genesis_allocation": tx.is_genesis_allocation,
                        "input_count": tx.inputs.len(),
                        "outputs": tx.outputs.iter().map(|output| json!({
                            "amount": output.amount,
                            "recipient": output.recipient_address
                        })).collect::<Vec<_>>()
                    })).collect::<Vec<_>>()
                })).collect::<Vec<_>>()))
            }
            "mempool" => {
                let pending = mempool.lock().unwrap();
                Some(json!(pending.iter().map(|tx| json!({
                    "hash": tx.hash().as_hex(),
                    "input_count": tx.inputs.len(),
                    "outputs": tx.outputs.iter().map(|output| json!({
                        "amount": output.amount,
                        "recipient": output.recipient_address
                    })).collect::<Vec<_>>()
                })).collect::<Vec<_>>()))
            }
            "balance" => {
                if let Some(addr) = params.get(0).and_then(|v| v.as_str()) {
                    let bc = chain.lock().unwrap();
                    let bal = bc.get_balance(addr);
                    Some(json!(bal))
                } else {
                    None
                }
            }
            "chain" => {
                let bc = chain.lock().unwrap();
                let summary = bc.chain_summary();
                Some(json!({
                    "height": bc.get_height(),
                    "blocks": summary.iter().map(|(i, h)| {
                        json!({"index": i, "hash": h.as_hex()})
                    }).collect::<Vec<_>>()
                }))
            }
            "create-wallet" => {
                let wallet = Wallet::new();
                Some(json!({
                    "address": wallet.address(),
                    "privateKey": wallet.private_key_hex()
                }))
            }
            "mine" => {
                // Mining creates no coins. It only confirms valid pending
                // transactions (or creates an empty block for demonstration).
                let mined_block = {
                    let mut bc = chain.lock().unwrap();
                    let pending_txs: Vec<Transaction> = mempool.lock().unwrap().iter().cloned().collect();
                    let block = Miner::new(NETWORK_DIFFICULTY_BITS).mine_tip(&bc, pending_txs.clone());
                    match bc.accept_block(block.clone()) {
                        Ok(()) => {
                            {
                                let mut mp = mempool.lock().unwrap();
                                mp.retain(|tx| bc.validate_transaction(tx).is_ok());
                            }
                            Some(block)
                        }
                        Err(error) => { eprintln!("Block mining failed: {}", error); None }
                    }
                };
                if let Some(block) = mined_block {
                    { let bc = chain.lock().unwrap(); toybit::persistence::save_chain(data_dir, &bc); }
                    network.broadcast_block(&block);
                    Some(json!({"status": "Block mined and added", "hash": block.hash().as_hex()}))
                } else {
                    Some(json!({"error": "Failed to mine block"}))
                }
            }
            "send" => {
                // send(from_private_key, to_address, amount)
                if let (Some(from_key_hex), Some(to_addr), Some(amount_val)) = (
                    params.get(0).and_then(|v| v.as_str()),
                    params.get(1).and_then(|v| v.as_str()),
                    params.get(2).and_then(|v| v.as_u64()),
                ) {
                    if amount_val == 0 || validate_address(to_addr).is_err() {
                        Some(json!({"error": "Amount must be positive and recipient address must be 32-byte hex"}))
                    } else {
                    // Parse the private key
                    match Wallet::from_private_key_hex(from_key_hex) {
                        Ok(from_wallet) => {
                            let from_addr = from_wallet.address();
                            
                            // Get UTXOs for the sender
                            let utxos = {
                                let bc = chain.lock().unwrap();
                                bc.get_utxos_for_address(&from_addr)
                            };
                            
                            // Simple UTXO selection: use first available UTXOs that cover the amount
                            let mut selected_utxos = vec![];
                            let mut total = 0u64;
                            
                            for utxo in utxos {
                                if total >= amount_val {
                                    break;
                                }
                                selected_utxos.push(utxo.clone());
                                total = total.saturating_add(utxo.amount);
                            }
                            
                            if total < amount_val {
                                Some(json!({"error": "Insufficient balance"}))
                            } else {
                                // Create transaction inputs
                                let inputs: Vec<TransactionInput> = selected_utxos.iter().map(|utxo| {
                                    TransactionInput {
                                        prev_tx_id: utxo.tx_id,
                                        output_index: utxo.output_index,
                                        signature: Signature { r: vec![], s: vec![] },
                                        public_key: from_wallet.public_key.clone(),
                                    }
                                }).collect();
                                
                                // Create transaction with outputs: payment to recipient + change back to sender
                                let mut outputs = vec![
                                    TransactionOutput {
                                        amount: amount_val,
                                        recipient_address: to_addr.to_string(),
                                    }
                                ];
                                
                                // Add change output if there's change
                                let change = total - amount_val;
                                if change > 0 {
                                    outputs.push(TransactionOutput {
                                        amount: change,
                                        recipient_address: from_addr.clone(),
                                    });
                                }
                                
                                // Build the transaction, then sign each input over the
                                // transaction's signing hash (hash with signatures blanked out).
                                let mut tx = Transaction::new(inputs, outputs);
                                let signing_hash = tx.signing_hash();
                                for input in tx.inputs.iter_mut() {
                                    input.signature = sign(signing_hash.as_bytes(), &from_wallet.private_key);
                                }

                                let tx_hash = tx.hash();
                                let admission = {
                                    // Validate and reserve the inputs atomically
                                    // with respect to block acceptance and other sends.
                                    let bc = chain.lock().unwrap();
                                    if let Err(error) = bc.validate_transaction(&tx) {
                                        Err(error)
                                    } else {
                                        let mut mp = mempool.lock().unwrap();
                                        let duplicate = mp.iter().any(|pending| pending.hash() == tx_hash);
                                        let conflict = tx.inputs.iter().any(|input| mp.iter().any(|pending|
                                            pending.inputs.iter().any(|other| other.prev_tx_id == input.prev_tx_id && other.output_index == input.output_index)));
                                        if duplicate || conflict { Err("Transaction duplicates or conflicts with a pending transaction".to_string()) }
                                        else { mp.push_back(tx.clone()); Ok(()) }
                                    }
                                };
                                match admission {
                                    Err(error) => Some(json!({"error": error})),
                                    Ok(()) => {
                                        network.broadcast_transaction(&tx);
                                        Some(json!({"status": "Transaction created and added to mempool", "hash": tx_hash.as_hex(), "to": to_addr, "amount": amount_val}))
                                    }
                                }
                            }
                        }
                        Err(_) => Some(json!({"error": "Invalid private key"}))
                    }
                    }
                } else {
                    None
                }
            }
            _ => None
        };

        if let Some(result) = result {
            serde_json::to_string(&json!({
                "jsonrpc": "2.0",
                "result": result,
                "id": id
            })).unwrap_or_default()
        } else {
            serde_json::to_string(&json!({
                "jsonrpc": "2.0",
                "error": {"code": -32602, "message": "Invalid params"},
                "id": id
            })).unwrap_or_default()
        }
    } else {
        serde_json::to_string(&json!({
            "jsonrpc": "2.0",
            "error": {"code": -32601, "message": "Method not found"},
            "id": Value::Null
        })).unwrap_or_default()
    }
}

