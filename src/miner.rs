use crate::block::Block;
use crate::chain::{Blockchain, NETWORK_DIFFICULTY_BITS};
use crate::hash::ToyHash;
use crate::transaction::Transaction;
use std::time::{SystemTime, UNIX_EPOCH};

/// Single-threaded Proof of Work miner. Mining does not create coins; the
/// only initial allocation is recorded in the genesis block.
pub struct Miner { pub difficulty: u32 }
impl Miner {
    pub fn new(difficulty: u32) -> Self { Self { difficulty } }

    pub fn mine_block(&self, prev_block_hash: ToyHash, transactions: Vec<Transaction>) -> Block {
        // Do not permit callers to mine with a weaker or different network target.
        let difficulty = if self.difficulty == NETWORK_DIFFICULTY_BITS { self.difficulty } else { NETWORK_DIFFICULTY_BITS };
        let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let mut block = Block::new(prev_block_hash, transactions, timestamp, difficulty);
        while !block.meets_difficulty() { block.header.nonce = block.header.nonce.wrapping_add(1); }
        block
    }

    pub fn mine_tip(&self, chain: &Blockchain, transactions: Vec<Transaction>) -> Block {
        self.mine_block(chain.get_tip_hash(), transactions)
    }
}
