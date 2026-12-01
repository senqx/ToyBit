use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use toybit::chain::NETWORK_DIFFICULTY_BITS;
use toybit::ecdsa::{sign, Signature};
use toybit::network::PeerNetwork;
use toybit::{Block, Blockchain, Transaction, TransactionInput, TransactionOutput, Wallet};

fn reserve_ports(count: usize) -> Vec<u16> {
    let listeners: Vec<TcpListener> = (0..count)
        .map(|_| TcpListener::bind("127.0.0.1:0").unwrap())
        .collect();
    let ports = listeners.iter().map(|listener| listener.local_addr().unwrap().port()).collect();
    drop(listeners);
    ports
}

fn wait_until(timeout: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if condition() { return true; }
        thread::sleep(Duration::from_millis(25));
    }
    condition()
}

#[test]
fn three_nodes_gossip_transaction_and_block() {
    let genesis_owner = Wallet::new();
    let recipient = Wallet::new();
    let mut genesis = Blockchain::new();
    genesis.add_genesis(&genesis_owner.address(), 500).unwrap();

    let chain_a = Arc::new(Mutex::new(genesis.clone()));
    let chain_b = Arc::new(Mutex::new(genesis.clone()));
    let chain_c = Arc::new(Mutex::new(genesis));
    let node_a = PeerNetwork::new(Arc::clone(&chain_a));
    let node_b = PeerNetwork::new(Arc::clone(&chain_b));
    let node_c = PeerNetwork::new(Arc::clone(&chain_c));
    let ports = reserve_ports(3);
    let addresses: Vec<String> = ports.iter().map(|port| format!("127.0.0.1:{}", port)).collect();

    for (index, node) in [&node_a, &node_b, &node_c].iter().enumerate() {
        node.start_listener(ports[index]);
    }
    thread::sleep(Duration::from_millis(150));

    node_a.add_peer(addresses[1].clone()); node_a.add_peer(addresses[2].clone());
    node_b.add_peer(addresses[0].clone()); node_b.add_peer(addresses[2].clone());
    node_c.add_peer(addresses[0].clone()); node_c.add_peer(addresses[1].clone());
    node_a.connect_to_peers(); node_b.connect_to_peers(); node_c.connect_to_peers();

    let genesis_tx = chain_a.lock().unwrap().blocks[0].transactions[0].hash();
    let mut tx = Transaction::new(
        vec![TransactionInput {
            prev_tx_id: genesis_tx,
            output_index: 0,
            signature: Signature { r: vec![], s: vec![] },
            public_key: genesis_owner.public_key.clone(),
        }],
        vec![TransactionOutput { amount: 500, recipient_address: recipient.address() }],
    );
    let signing_hash = tx.signing_hash();
    tx.inputs[0].signature = sign(signing_hash.as_bytes(), &genesis_owner.private_key);
    node_a.broadcast_transaction(&tx);

    assert!(wait_until(Duration::from_secs(8), || {
        node_a.mempool.lock().unwrap().iter().any(|pending| pending.hash() == tx.hash())
            && node_b.mempool.lock().unwrap().iter().any(|pending| pending.hash() == tx.hash())
            && node_c.mempool.lock().unwrap().iter().any(|pending| pending.hash() == tx.hash())
    }), "transaction did not reach all three node mempools");

    let mut block = Block::new(chain_a.lock().unwrap().get_tip_hash(), vec![tx], 1, NETWORK_DIFFICULTY_BITS);
    while !block.meets_difficulty() { block.header.nonce = block.header.nonce.wrapping_add(1); }
    chain_a.lock().unwrap().accept_block(block.clone()).unwrap();
    node_a.broadcast_block(&block);

    assert!(wait_until(Duration::from_secs(8), || {
        chain_a.lock().unwrap().get_height() == 2
            && chain_b.lock().unwrap().get_height() == 2
            && chain_c.lock().unwrap().get_height() == 2
    }), "mined block did not reach all three nodes");
    assert_eq!(chain_a.lock().unwrap().get_balance(&recipient.address()), 500);
    assert_eq!(chain_b.lock().unwrap().get_balance(&recipient.address()), 500);
    assert_eq!(chain_c.lock().unwrap().get_balance(&recipient.address()), 500);
}
