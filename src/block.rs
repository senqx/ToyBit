use crate::hash::{hash, ToyHash};
use crate::transaction::Transaction;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlockHeader {
    pub prev_block_hash: ToyHash,
    /// BLAKE2s commitment to the canonical serialized transaction list.
    /// This is deliberately not a Merkle root; Merkle proofs are out of scope.
    pub tx_commitment: ToyHash,
    pub timestamp: u64,
    pub difficulty: u32,
    pub nonce: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Block {
    pub header: BlockHeader,
    pub transactions: Vec<Transaction>,
}

impl Block {
    pub fn new(prev_block_hash: ToyHash, transactions: Vec<Transaction>, timestamp: u64, difficulty: u32) -> Self {
        let tx_commitment = Self::compute_transaction_commitment(&transactions);
        Self {
            header: BlockHeader { prev_block_hash, tx_commitment, timestamp, difficulty, nonce: 0 },
            transactions,
        }
    }

    pub fn compute_transaction_commitment(transactions: &[Transaction]) -> ToyHash {
        let bytes = serde_json::to_vec(transactions).expect("serializing transactions should not fail");
        hash(&bytes)
    }

    pub fn hash(&self) -> ToyHash {
        let serialized = serde_json::to_vec(&self.header).expect("serializing block header should not fail");
        hash(&serialized)
    }

    pub fn meets_difficulty(&self) -> bool {
        if self.header.difficulty > 256 { return false; }
        let mut leading_zeros = 0u32;
        for byte in self.hash().as_bytes() {
            if *byte == 0 { leading_zeros += 8; }
            else { leading_zeros += byte.leading_zeros(); break; }
        }
        leading_zeros >= self.header.difficulty
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn block_hash_is_deterministic() {
        let block = Block::new(hash(b"genesis"), vec![], 0, 1);
        assert_eq!(block.hash(), block.hash());
    }
    #[test]
    fn transaction_commitment_changes_with_transaction_list() {
        let a = Transaction::genesis_allocation("a".into(), 10);
        let b = Transaction::genesis_allocation("b".into(), 10);
        assert_ne!(Block::compute_transaction_commitment(&[a]), Block::compute_transaction_commitment(&[b]));
    }
    #[test]
    fn tampered_commitment_is_detectable() {
        let tx = Transaction::genesis_allocation("a".into(), 10);
        let block = Block::new(hash(b"prev"), vec![tx.clone()], 0, 1);
        assert_ne!(block.header.tx_commitment, hash(b"wrong"));
        assert_eq!(block.header.tx_commitment, Block::compute_transaction_commitment(&[tx]));
    }
}
