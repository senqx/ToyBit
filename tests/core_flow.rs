use toybit::chain::NETWORK_DIFFICULTY_BITS;
use toybit::ecdsa::{sign, Signature};
use toybit::{Block, Blockchain, Transaction, TransactionInput, TransactionOutput, Wallet};

fn mine_and_accept(chain: &mut Blockchain, transactions: Vec<Transaction>) {
    let parent_time = chain.blocks.last().unwrap().header.timestamp;
    let mut block = Block::new(
        chain.get_tip_hash(),
        transactions,
        parent_time + 1,
        NETWORK_DIFFICULTY_BITS,
    );
    while !block.meets_difficulty() {
        block.header.nonce = block.header.nonce.wrapping_add(1);
    }
    chain.accept_block(block).expect("valid block should be accepted");
}

#[test]
fn genesis_to_signed_multi_output_transfer() {
    let alice = Wallet::new();
    let bob = Wallet::new();
    let carol = Wallet::new();
    let mut chain = Blockchain::new();
    chain.add_genesis(&alice.address(), 1_000).unwrap();

    let genesis_id = chain.blocks[0].transactions[0].hash();
    let input = TransactionInput {
        prev_tx_id: genesis_id,
        output_index: 0,
        signature: Signature { r: vec![], s: vec![] },
        public_key: alice.public_key.clone(),
    };
    let mut tx = Transaction::new(
        vec![input],
        vec![
            TransactionOutput { amount: 400, recipient_address: bob.address() },
            TransactionOutput { amount: 600, recipient_address: carol.address() },
        ],
    );
    let signing_hash = tx.signing_hash();
    tx.inputs[0].signature = sign(signing_hash.as_bytes(), &alice.private_key);
    chain.validate_transaction(&tx).unwrap();
    mine_and_accept(&mut chain, vec![tx]);

    assert_eq!(chain.get_balance(&bob.address()), 400);
    assert_eq!(chain.get_balance(&carol.address()), 600);
    assert_eq!(chain.get_balance(&alice.address()), 0);
}

#[test]
fn another_wallet_cannot_spend_genesis_allocation() {
    let alice = Wallet::new();
    let mallory = Wallet::new();
    let mut chain = Blockchain::new();
    chain.add_genesis(&alice.address(), 500).unwrap();

    let genesis_id = chain.blocks[0].transactions[0].hash();
    let mut forged = Transaction::new(
        vec![TransactionInput {
            prev_tx_id: genesis_id,
            output_index: 0,
            signature: Signature { r: vec![], s: vec![] },
            public_key: mallory.public_key.clone(),
        }],
        vec![TransactionOutput { amount: 500, recipient_address: mallory.address() }],
    );
    let signing_hash = forged.signing_hash();
    forged.inputs[0].signature = sign(signing_hash.as_bytes(), &mallory.private_key);

    assert!(chain.validate_transaction(&forged).is_err());
    assert_eq!(chain.get_balance(&alice.address()), 500);
    assert_eq!(chain.get_balance(&mallory.address()), 0);
}
