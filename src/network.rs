use crate::block::Block;
use crate::chain::Blockchain;
use crate::transaction::Transaction;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::collections::{HashSet, VecDeque};
use std::net::{TcpListener, TcpStream};
use std::io::{Write, BufRead, BufReader};
use std::thread;
use std::time::Duration;

pub type ChainRef = Arc<Mutex<Blockchain>>;
pub type MempoolRef = Arc<Mutex<VecDeque<Transaction>>>;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum GossipMessage {
    #[serde(rename = "block")]
    Block { block: Block },
    #[serde(rename = "tx")]
    Transaction { tx: Transaction },
    #[serde(rename = "sync_request")]
    SyncRequest { height: usize },
    #[serde(rename = "sync_response")]
    SyncResponse { blocks: Vec<Block> },
}

pub struct PeerNetwork {
    pub chain: ChainRef,
    pub peers: Arc<Mutex<Vec<String>>>,
    pub seen_hashes: Arc<Mutex<HashSet<String>>>,
    /// Data directory to persist the chain to after it changes via gossip.
    /// `None` means persistence is disabled (e.g. in unit tests).
    pub data_dir: Option<String>,
    pub mempool: MempoolRef,
}

impl PeerNetwork {
    pub fn new(chain: ChainRef) -> Self {
        PeerNetwork {
            chain,
            peers: Arc::new(Mutex::new(vec![])),
            seen_hashes: Arc::new(Mutex::new(HashSet::new())),
            data_dir: None,
            mempool: Arc::new(Mutex::new(VecDeque::new())),
        }
    }

    pub fn with_data_dir(chain: ChainRef, data_dir: String) -> Self {
        PeerNetwork {
            chain,
            peers: Arc::new(Mutex::new(vec![])),
            seen_hashes: Arc::new(Mutex::new(HashSet::new())),
            data_dir: Some(data_dir),
            mempool: Arc::new(Mutex::new(VecDeque::new())),
        }
    }

    pub fn with_data_dir_and_mempool(chain: ChainRef, data_dir: String, mempool: MempoolRef) -> Self {
        PeerNetwork {
            chain,
            peers: Arc::new(Mutex::new(vec![])),
            seen_hashes: Arc::new(Mutex::new(HashSet::new())),
            data_dir: Some(data_dir),
            mempool,
        }
    }

    pub fn add_peer(&self, addr: String) {
        let mut peers = self.peers.lock().unwrap();
        if !peers.contains(&addr) {
            peers.push(addr);
        }
    }

    pub fn start_listener(&self, port: u16) {
        let chain_clone = Arc::clone(&self.chain);
        let peers_clone = Arc::clone(&self.peers);
        let seen_clone = Arc::clone(&self.seen_hashes);
        let data_dir_clone = self.data_dir.clone();
        let mempool_clone = Arc::clone(&self.mempool);

        thread::spawn(move || {
            let listener = match TcpListener::bind(format!("127.0.0.1:{}", port)) {
                Ok(l) => {
                    eprintln!("Peer listener started on port {}", port);
                    l
                }
                Err(e) => {
                    eprintln!("Failed to bind listener on port {}: {}", port, e);
                    return;
                }
            };

            listener.set_nonblocking(false).unwrap();
            for stream_result in listener.incoming() {
                match stream_result {
                    Ok(stream) => {
                        let chain = Arc::clone(&chain_clone);
                        let peers = Arc::clone(&peers_clone);
                        let seen = Arc::clone(&seen_clone);
                        let data_dir = data_dir_clone.clone();
                        let mempool = Arc::clone(&mempool_clone);
                        thread::spawn(move || {
                            if let Err(e) = handle_peer_connection(stream, chain, peers, seen, data_dir, mempool) {
                                eprintln!("Peer connection error: {}", e);
                            }
                        });
                    }
                    Err(e) => eprintln!("Accept error: {}", e),
                }
            }
        });
    }

    pub fn connect_to_peers(&self) {
        let chain = Arc::clone(&self.chain);
        let peers = Arc::clone(&self.peers);
        let seen = Arc::clone(&self.seen_hashes);
        let data_dir = self.data_dir.clone();
        let mempool = Arc::clone(&self.mempool);

        // Clone peer list for outbound connections
        let peers_to_connect: Vec<String> = {
            let p = peers.lock().unwrap();
            p.clone()
        };

        for peer_addr in peers_to_connect {
            let chain_clone = Arc::clone(&chain);
            let peers_clone = Arc::clone(&peers);
            let seen_clone = Arc::clone(&seen);
            let data_dir_clone = data_dir.clone();
            let mempool_clone = Arc::clone(&mempool);
            let peer_addr_clone = peer_addr.clone();

            thread::spawn(move || {
                // Brief delay to allow peer listener to start
                thread::sleep(Duration::from_millis(100));

                match TcpStream::connect(&peer_addr_clone) {
                    Ok(stream) => {
                        eprintln!("Connected to peer {}", peer_addr_clone);
                        // Send initial sync request
                        let (local_height, local_blocks) = {
                            let bc = chain_clone.lock().unwrap();
                            (bc.get_height(), bc.blocks.clone())
                        };
                        let request = GossipMessage::SyncRequest { height: local_height };
                        let local_chain = GossipMessage::SyncResponse { blocks: local_blocks };
                        if let Ok(mut stream_clone) = stream.try_clone() {
                            if let Ok(json) = serde_json::to_string(&request) {
                                let _ = stream_clone.write_all(format!("{}\n", json).as_bytes());
                            }
                            // Send our own candidate as well. This makes the
                            // initial synchronization bidirectional: a peer
                            // with more work can update the newly connected node,
                            // and vice versa.
                            if let Ok(json) = serde_json::to_string(&local_chain) {
                                let _ = stream_clone.write_all(format!("{}\n", json).as_bytes());
                            }
                            let _ = stream_clone.flush();
                        }

                        if let Err(e) = handle_peer_connection(stream, chain_clone, peers_clone, seen_clone, data_dir_clone, mempool_clone) {
                            eprintln!("Error communicating with peer {}: {}", peer_addr_clone, e);
                        }
                    }
                    Err(e) => {
                        eprintln!("Failed to connect to peer {}: {}", peer_addr_clone, e);
                    }
                }
            });
        }

        thread::sleep(Duration::from_millis(200));
    }

    pub fn broadcast_block(&self, block: &Block) {
        let msg = GossipMessage::Block { block: block.clone() };
        if let Ok(json) = serde_json::to_string(&msg) {
            self.broadcast_message(&json);
        }
    }

    pub fn broadcast_transaction(&self, tx: &Transaction) {
        let msg = GossipMessage::Transaction { tx: tx.clone() };
        if let Ok(json) = serde_json::to_string(&msg) {
            self.broadcast_message(&json);
        }
    }

    fn broadcast_message(&self, json: &str) {
        let peers: Vec<String> = {
            let p = self.peers.lock().unwrap();
            p.clone()
        };

        for peer_addr in peers {
            let json_clone = json.to_string();
            thread::spawn(move || {
                if let Ok(mut stream) = TcpStream::connect(&peer_addr) {
                    let _ = stream.write_all(format!("{}\n", json_clone).as_bytes());
                    let _ = stream.flush();
                }
            });
        }
    }

    pub fn should_process(&self, hash_str: &str) -> bool {
        let mut seen = self.seen_hashes.lock().unwrap();
        if seen.contains(hash_str) {
            false
        } else {
            seen.insert(hash_str.to_string());
            true
        }
    }
}

fn handle_peer_connection(
    stream: TcpStream,
    chain: ChainRef,
    peers: Arc<Mutex<Vec<String>>>,
    seen: Arc<Mutex<HashSet<String>>>,
    data_dir: Option<String>,
    mempool: MempoolRef,
) -> Result<(), Box<dyn std::error::Error>> {
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;

    // Cap how large a single gossip message line can be. This is a toy
    // network with no authentication between peers, so without a limit a
    // malicious or buggy peer could send an arbitrarily large line and force
    // this node to buffer/allocate without bound (a simple DoS).
    const MAX_GOSSIP_LINE_BYTES: usize = 10 * 1024 * 1024; // 10 MB is generous for toy blocks/txs

    let mut reader = BufReader::new(stream.try_clone()?);

    loop {
        // Read one newline-delimited message while enforcing the size limit
        // before allocating an unbounded String (BufRead::lines alone would
        // allocate the entire hostile line before we could inspect its size).
        let mut raw_line = Vec::new();
        let mut oversized = false;
        let mut saw_bytes = false;
        loop {
            let available = reader.fill_buf()?;
            if available.is_empty() { break; }
            saw_bytes = true;
            if let Some(newline) = available.iter().position(|byte| *byte == b'\n') {
                let count = newline + 1;
                if !oversized && raw_line.len() + count <= MAX_GOSSIP_LINE_BYTES {
                    raw_line.extend_from_slice(&available[..count]);
                } else { oversized = true; }
                reader.consume(count);
                break;
            } else {
                let count = available.len();
                if !oversized && raw_line.len() + count <= MAX_GOSSIP_LINE_BYTES {
                    raw_line.extend_from_slice(available);
                } else { oversized = true; }
                reader.consume(count);
            }
        }
        if !saw_bytes && raw_line.is_empty() { break; }
        if oversized {
            eprintln!("Dropping oversized gossip message (limit {} bytes)", MAX_GOSSIP_LINE_BYTES);
            continue;
        }
        let line = String::from_utf8_lossy(&raw_line);
        let line = line.trim_end_matches(&['\r', '\n'][..]);
        if line.trim().is_empty() { continue; }

        if let Ok(msg) = serde_json::from_str::<GossipMessage>(line) {
            match msg {
                GossipMessage::Block { block } => {
                    let hash_str = format!("{:?}", block.hash());
                    let result = {
                        let mut bc = chain.lock().unwrap();
                        bc.accept_block(block.clone())
                    };

                    match result {
                        Ok(_) => {
                            if !should_process_message(&seen, &hash_str) { continue; }
                            eprintln!("Block accepted from peer");
                            {
                                let bc = chain.lock().unwrap();
                                let mut mp = mempool.lock().unwrap();
                                mp.retain(|pending| bc.validate_transaction(pending).is_ok());
                            }
                            if let Some(dir) = &data_dir {
                                let bc = chain.lock().unwrap();
                                crate::persistence::save_chain(dir, &bc);
                            }
                            // Re-broadcast to other peers
                            let peer_list: Vec<String> = peers.lock().unwrap().clone();
                            for peer_addr in peer_list {
                                let block_clone = block.clone();
                                if let Ok(json) = serde_json::to_string(&GossipMessage::Block {
                                    block: block_clone,
                                }) {
                                    thread::spawn(move || {
                                        if let Ok(mut s) = TcpStream::connect(&peer_addr) {
                                            let _ = s.write_all(format!("{}\n", json).as_bytes());
                                            let _ = s.flush();
                                        }
                                    });
                                }
                            }
                        }
                        Err(e) => {
                            eprintln!("Block validation failed: {}", e);
                            if e.contains("current chain tip") {
                                request_full_chains_from_peers(
                                    Arc::clone(&chain), Arc::clone(&peers), Arc::clone(&mempool),
                                    data_dir.clone(),
                                );
                            }
                        }
                    }
                }
                GossipMessage::Transaction { tx } => {
                    let hash_str = format!("{:?}", tx.hash());

                    // Validate against the current UTXO set before admitting
                    // the transaction to the mempool. A valid signature alone
                    // does not establish ownership or prevent double-spends.
                    let accepted = {
                        // Keep the chain lock while checking and inserting so
                        // a block cannot spend the same UTXO between validation
                        // and mempool admission.
                        let bc = chain.lock().unwrap();
                        if let Err(error) = bc.validate_transaction(&tx) {
                            eprintln!("Transaction rejected from peer: {}", error);
                            false
                        } else {
                            let mut mp = mempool.lock().unwrap();
                            let tx_hash = tx.hash();
                            let duplicate = mp.iter().any(|pending| pending.hash() == tx_hash);
                            let conflicts = tx.inputs.iter().any(|input| mp.iter().any(|pending|
                                pending.inputs.iter().any(|other|
                                    other.prev_tx_id == input.prev_tx_id && other.output_index == input.output_index)));
                            if duplicate || conflicts { false } else { mp.push_back(tx.clone()); true }
                        }
                    };
                    if !accepted { continue; }
                    if !should_process_message(&seen, &hash_str) { continue; }
                    eprintln!("Validated transaction admitted to mempool");
                    let peer_list: Vec<String> = peers.lock().unwrap().clone();
                    for peer_addr in peer_list {
                        let tx_clone = tx.clone();
                        if let Ok(json) = serde_json::to_string(&GossipMessage::Transaction { tx: tx_clone }) {
                            thread::spawn(move || {
                                if let Ok(mut s) = TcpStream::connect(&peer_addr) {
                                    let _ = s.write_all(format!("{}\n", json).as_bytes());
                                    let _ = s.flush();
                                }
                            });
                        }
                    }
                }
                GossipMessage::SyncRequest { height } => {
                    eprintln!("Peer requested sync, their height: {}", height);
                    let blocks_to_send = {
                        let bc = chain.lock().unwrap();
                        // Send the complete chain so the receiver can validate
                        // it from genesis and resolve equal-height forks.
                        let _peer_height = height;
                        bc.blocks.clone()
                    };

                    if !blocks_to_send.is_empty() {
                        eprintln!("Sending {} blocks to peer", blocks_to_send.len());
                        let msg = GossipMessage::SyncResponse {
                            blocks: blocks_to_send,
                        };
                        if let Ok(json) = serde_json::to_string(&msg) {
                            if let Ok(mut stream_clone) = stream.try_clone() {
                                let _ = stream_clone.write_all(format!("{}\n", json).as_bytes());
                                let _ = stream_clone.flush();
                            }
                        }
                    }
                }
                GossipMessage::SyncResponse { blocks } => {
                    eprintln!("Received {} blocks from peer", blocks.len());
                    let mut bc = chain.lock().unwrap();
                    match bc.consider_chain(blocks) {
                        Ok(true) => {
                            eprintln!("A higher-work (or tie-break-winning) chain was adopted");
                            let mut mp = mempool.lock().unwrap();
                            mp.retain(|tx| bc.validate_transaction(tx).is_ok());
                            if let Some(dir) = &data_dir { crate::persistence::save_chain(dir, &bc); }
                        }
                        Ok(false) => eprintln!("Received chain does not have more work"),
                        Err(e) => eprintln!("Candidate chain rejected: {}", e),
                    }
                }
            }
        }
    }

    Ok(())
}

fn request_full_chains_from_peers(
    chain: ChainRef,
    peers: Arc<Mutex<Vec<String>>>,
    mempool: MempoolRef,
    data_dir: Option<String>,
) {
    let addresses = peers.lock().unwrap().clone();
    for address in addresses {
        let chain_ref = Arc::clone(&chain);
        let mempool_ref = Arc::clone(&mempool);
        let data_dir_ref = data_dir.clone();
        thread::spawn(move || {
            let Ok(mut socket) = TcpStream::connect(&address) else { return; };
            let height = chain_ref.lock().unwrap().get_height();
            let request = GossipMessage::SyncRequest { height };
            let Ok(json) = serde_json::to_string(&request) else { return; };
            if socket.write_all(format!("{}\n", json).as_bytes()).is_err() { return; }
            let _ = socket.set_read_timeout(Some(Duration::from_secs(10)));
            let mut line = String::new();
            if BufReader::new(socket).read_line(&mut line).is_err() { return; }
            let Ok(GossipMessage::SyncResponse { blocks }) = serde_json::from_str::<GossipMessage>(&line) else { return; };
            let mut bc = chain_ref.lock().unwrap();
            if matches!(bc.consider_chain(blocks), Ok(true)) {
                let mut mp = mempool_ref.lock().unwrap();
                mp.retain(|tx| bc.validate_transaction(tx).is_ok());
                if let Some(dir) = data_dir_ref { crate::persistence::save_chain(&dir, &bc); }
            }
        });
    }
}

// Cap the dedup set so a long-running node (or an attacker flooding it with
// many distinct bogus block/tx hashes) can't grow this set forever and
// exhaust memory. This is a crude bound, not an LRU, but it's enough to turn
// "unbounded growth" into "bounded growth with occasional re-processing of
// an old message" for a toy node.
const MAX_SEEN_HASHES: usize = 100_000;

fn should_process_message(seen: &Arc<Mutex<HashSet<String>>>, hash_str: &str) -> bool {
    let mut seen_set = seen.lock().unwrap();
    if seen_set.contains(hash_str) {
        false
    } else {
        if seen_set.len() >= MAX_SEEN_HASHES {
            seen_set.clear();
        }
        seen_set.insert(hash_str.to_string());
        true
    }
}
