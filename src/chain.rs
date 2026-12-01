use crate::block::Block;
use crate::hash::{hash, ToyHash};
use crate::transaction::Transaction;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Fixed network-wide target: sixteen leading zero bits in the 256-bit hash.
pub const NETWORK_DIFFICULTY_BITS: u32 = 16;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UTXO {
    pub tx_id: ToyHash,
    pub output_index: usize,
    pub amount: u64,
    pub recipient_address: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Blockchain {
    pub blocks: Vec<Block>,
    #[serde(skip)]
    pub utxo_set: HashMap<(ToyHash, usize), UTXO>,
}

impl Blockchain {
    pub fn new() -> Self { Self { blocks: Vec::new(), utxo_set: HashMap::new() } }

    pub fn from_blocks(blocks: Vec<Block>) -> Result<Self, String> {
        if blocks.is_empty() {
            return Err("A persisted or candidate chain must contain a genesis block".into());
        }
        let mut chain = Self::new();
        for block in blocks { chain.accept_block(block)?; }
        Ok(chain)
    }

    /// The genesis allocation is the only coin-creation operation in this
    /// project. Normal blocks never create coins or contain genesis allocations.
    pub fn genesis_block(initial_owner: &str, initial_amount: u64) -> Block {
        let allocation = Transaction::genesis_allocation(initial_owner.to_string(), initial_amount);
        let mut block = Block::new(hash(&[]), vec![allocation], 0, NETWORK_DIFFICULTY_BITS);
        while !block.meets_difficulty() { block.header.nonce = block.header.nonce.wrapping_add(1); }
        block
    }

    pub fn add_genesis(&mut self, initial_owner: &str, initial_amount: u64) -> Result<(), String> {
        if !self.blocks.is_empty() { return Err("Genesis already exists".into()); }
        if initial_amount == 0 { return Err("Genesis allocation must be positive".into()); }
        if !is_address(initial_owner) { return Err("Genesis owner must be a 32-byte hexadecimal address".into()); }
        self.accept_block(Self::genesis_block(initial_owner, initial_amount))
    }

    pub fn accept_block(&mut self, block: Block) -> Result<(), String> {
        if block.header.difficulty != NETWORK_DIFFICULTY_BITS {
            return Err("Block declares a difficulty different from the network difficulty".into());
        }
        if !block.meets_difficulty() { return Err("Block does not meet network Proof of Work".into()); }
        let expected_commitment = Block::compute_transaction_commitment(&block.transactions);
        if expected_commitment != block.header.tx_commitment { return Err("Invalid transaction commitment".into()); }

        if self.blocks.is_empty() {
            if block.header.prev_block_hash != hash(&[]) { return Err("Genesis must reference the null hash".into()); }
            if block.header.timestamp != 0 { return Err("Genesis timestamp must be zero".into()); }
            if block.transactions.len() != 1 || !block.transactions[0].is_genesis_allocation {
                return Err("Genesis must contain exactly one initial allocation transaction".into());
            }
            let genesis = &block.transactions[0];
            if !genesis.inputs.is_empty() || genesis.outputs.len() != 1 || genesis.outputs[0].amount == 0
                || !is_address(&genesis.outputs[0].recipient_address) {
                return Err("Invalid genesis allocation".into());
            }
        } else {
            let tip = self.blocks.last().expect("nonempty chain");
            if block.header.prev_block_hash != tip.hash() { return Err("Block does not extend the current chain tip".into()); }
            if block.header.timestamp < tip.header.timestamp { return Err("Block timestamp precedes its parent".into()); }
            if block.transactions.iter().any(|tx| tx.is_genesis_allocation) {
                return Err("Genesis allocations are only permitted in the genesis block".into());
            }
        }

        self.apply_block_to_utxos(&block)?;
        self.blocks.push(block);
        Ok(())
    }

    fn apply_block_to_utxos(&mut self, block: &Block) -> Result<(), String> {
        if self.blocks.is_empty() {
            let tx = &block.transactions[0];
            let tx_id = tx.hash();
            let output = &tx.outputs[0];
            self.utxo_set.insert((tx_id, 0), UTXO {
                tx_id, output_index: 0, amount: output.amount,
                recipient_address: output.recipient_address.clone(),
            });
            return Ok(());
        }

        let mut seen_tx_ids = HashSet::new();
        for prior in &self.blocks { for tx in &prior.transactions { seen_tx_ids.insert(tx.hash()); } }
        let mut seen_inputs: HashSet<(ToyHash, usize)> = HashSet::new();
        let mut remove = Vec::new();
        let mut insert = Vec::new();

        // Validate the entire block against the pre-block UTXO snapshot first.
        // State is mutated only after every transaction has passed.
        for tx in &block.transactions {
            if tx.is_genesis_allocation { return Err("Genesis allocation is forbidden after genesis".into()); }
            if tx.inputs.is_empty() || tx.outputs.is_empty() { return Err("Transactions need at least one input and output".into()); }
            if !seen_tx_ids.insert(tx.hash()) { return Err("Duplicate transaction".into()); }
            if !tx.verify_signatures() { return Err("Invalid transaction signature".into()); }

            let mut total_in = 0u64;
            for input in &tx.inputs {
                let key = (input.prev_tx_id, input.output_index);
                if !seen_inputs.insert(key) { return Err("UTXO is spent more than once in this block".into()); }
                let utxo = self.utxo_set.get(&key).ok_or_else(|| "Referenced UTXO does not exist or is already spent".to_string())?;
                let owner = hash(input.public_key.as_bytes()).as_hex();
                if owner != utxo.recipient_address { return Err("Input public key does not own the referenced UTXO".into()); }
                total_in = total_in.checked_add(utxo.amount).ok_or_else(|| "Input amount overflow".to_string())?;
                remove.push(key);
            }

            let mut total_out = 0u64;
            for output in &tx.outputs {
                if output.amount == 0 { return Err("Transaction outputs must be positive".into()); }
                if !is_address(&output.recipient_address) { return Err("Invalid recipient address".into()); }
                total_out = total_out.checked_add(output.amount).ok_or_else(|| "Output amount overflow".to_string())?;
            }
            if total_in != total_out {
                return Err(format!("Input and output totals must be equal ({} != {})", total_in, total_out));
            }

            let tx_id = tx.hash();
            for (index, output) in tx.outputs.iter().enumerate() {
                insert.push(((tx_id, index), UTXO {
                    tx_id, output_index: index, amount: output.amount,
                    recipient_address: output.recipient_address.clone(),
                }));
            }
        }

        for key in remove { self.utxo_set.remove(&key); }
        for (key, utxo) in insert { self.utxo_set.insert(key, utxo); }
        Ok(())
    }

    /// Consider a complete candidate chain received during synchronization.
    /// All blocks are revalidated from genesis. Since network difficulty is
    /// fixed, the chain with the most blocks has the greatest cumulative work.
    /// Equal-work ties are resolved by choosing the lexicographically smaller tip hash.
    pub fn consider_chain(&mut self, candidate_blocks: Vec<Block>) -> Result<bool, String> {
        let candidate = Blockchain::from_blocks(candidate_blocks)?;
        if !self.blocks.is_empty() && !candidate.blocks.is_empty()
            && candidate.blocks[0].hash() != self.blocks[0].hash() {
            return Err("Candidate chain has a different genesis block".into());
        }
        if candidate.blocks.len() < self.blocks.len() { return Ok(false); }
        if candidate.blocks.len() == self.blocks.len() {
            let candidate_tip = candidate.get_tip_hash();
            let current_tip = self.get_tip_hash();
            if candidate_tip.as_bytes() >= current_tip.as_bytes() { return Ok(false); }
        }
        *self = candidate;
        Ok(true)
    }

    /// Validate a pending transaction against the current UTXO set without
    /// mutating it. The mempool uses this before accepting gossip/RPC input.
    pub fn validate_transaction(&self, tx: &Transaction) -> Result<(), String> {
        if tx.is_genesis_allocation { return Err("Genesis allocations are not accepted into the mempool".into()); }
        if tx.inputs.is_empty() || tx.outputs.is_empty() { return Err("Transaction needs inputs and outputs".into()); }
        if !tx.verify_signatures() { return Err("Invalid transaction signature".into()); }
        let mut seen = HashSet::new();
        let mut total_in = 0u64;
        for input in &tx.inputs {
            let key = (input.prev_tx_id, input.output_index);
            if !seen.insert(key) { return Err("Duplicate transaction input".into()); }
            let utxo = self.utxo_set.get(&key).ok_or_else(|| "Unknown or already spent UTXO".to_string())?;
            if hash(input.public_key.as_bytes()).as_hex() != utxo.recipient_address {
                return Err("Input public key does not own the referenced UTXO".into());
            }
            total_in = total_in.checked_add(utxo.amount).ok_or_else(|| "Input amount overflow".to_string())?;
        }
        let mut total_out = 0u64;
        for output in &tx.outputs {
            if output.amount == 0 || !is_address(&output.recipient_address) { return Err("Invalid transaction output".into()); }
            total_out = total_out.checked_add(output.amount).ok_or_else(|| "Output amount overflow".to_string())?;
        }
        if total_in != total_out { return Err("Input and output totals must be equal".into()); }
        Ok(())
    }

    pub fn get_balance(&self, address: &str) -> u64 {
        self.utxo_set.values().filter(|u| u.recipient_address == address)
            .fold(0u64, |sum, u| sum.saturating_add(u.amount))
    }
    pub fn get_utxos_for_address(&self, address: &str) -> Vec<UTXO> {
        self.utxo_set.values().filter(|u| u.recipient_address == address).cloned().collect()
    }
    pub fn get_tip_hash(&self) -> ToyHash {
        self.blocks.last().map(|b| b.hash()).unwrap_or_else(|| hash(&[]))
    }
    pub fn get_height(&self) -> usize { self.blocks.len() }
    pub fn chain_summary(&self) -> Vec<(usize, ToyHash)> {
        self.blocks.iter().enumerate().map(|(i, b)| (i, b.hash())).collect()
    }
}
impl Default for Blockchain { fn default() -> Self { Self::new() } }

fn is_address(address: &str) -> bool {
    hex::decode(address).map(|bytes| bytes.len() == 32 && hex::encode(bytes) == address).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ecdsa::{sign, Signature};
    use crate::transaction::{TransactionInput, TransactionOutput};
    use crate::wallet::Wallet;

    fn signed_spend(owner: &Wallet, prev: ToyHash, index: usize, outputs: Vec<TransactionOutput>) -> Transaction {
        let input = TransactionInput { prev_tx_id: prev, output_index: index,
            signature: Signature { r: vec![], s: vec![] }, public_key: owner.public_key.clone() };
        let mut tx = Transaction::new(vec![input], outputs);
        let digest = tx.signing_hash();
        tx.inputs[0].signature = sign(digest.as_bytes(), &owner.private_key);
        tx
    }
    fn mine_next(chain: &mut Blockchain, txs: Vec<Transaction>) -> Result<(), String> {
        let mut block = Block::new(chain.get_tip_hash(), txs,
            chain.blocks.last().unwrap().header.timestamp + 1, NETWORK_DIFFICULTY_BITS);
        while !block.meets_difficulty() { block.header.nonce += 1; }
        chain.accept_block(block)
    }

    #[test] fn empty_candidate_chain_is_rejected() {
        assert!(Blockchain::from_blocks(Vec::new()).is_err());
    }

    #[test] fn genesis_creates_initial_allocation() {
        let owner = Wallet::new(); let mut chain = Blockchain::new();
        chain.add_genesis(&owner.address(), 100).unwrap();
        assert_eq!(chain.get_balance(&owner.address()), 100);
    }
    #[test] fn owner_can_spend_genesis_utxo() {
        let alice = Wallet::new(); let bob = Wallet::new(); let mut chain = Blockchain::new();
        chain.add_genesis(&alice.address(), 100).unwrap();
        let genesis_tx = chain.blocks[0].transactions[0].hash();
        let tx = signed_spend(&alice, genesis_tx, 0, vec![TransactionOutput { amount: 100, recipient_address: bob.address() }]);
        mine_next(&mut chain, vec![tx]).unwrap();
        assert_eq!(chain.get_balance(&bob.address()), 100);
        assert_eq!(chain.get_balance(&alice.address()), 0);
    }
    #[test] fn another_wallet_cannot_spend_someone_elses_utxo() {
        let alice = Wallet::new(); let mallory = Wallet::new(); let bob = Wallet::new();
        let mut chain = Blockchain::new(); chain.add_genesis(&alice.address(), 100).unwrap();
        let genesis_tx = chain.blocks[0].transactions[0].hash();
        let forged = signed_spend(&mallory, genesis_tx, 0, vec![TransactionOutput { amount: 100, recipient_address: bob.address() }]);
        assert!(chain.validate_transaction(&forged).is_err());
        assert!(mine_next(&mut chain, vec![forged]).is_err());
        assert_eq!(chain.get_balance(&alice.address()), 100);
    }
    #[test] fn genesis_allocation_after_genesis_is_rejected() {
        let alice = Wallet::new(); let mut chain = Blockchain::new();
        chain.add_genesis(&alice.address(), 100).unwrap();
        let allocation = Transaction::genesis_allocation(alice.address(), 50);
        assert!(mine_next(&mut chain, vec![allocation]).is_err());
        assert_eq!(chain.get_balance(&alice.address()), 100);
    }
    #[test] fn block_with_wrong_difficulty_is_rejected() {
        let alice = Wallet::new(); let mut chain = Blockchain::new(); chain.add_genesis(&alice.address(), 100).unwrap();
        let block = Block::new(chain.get_tip_hash(), vec![], 1, 0);
        assert!(chain.accept_block(block).is_err());
    }
    #[test] fn multiple_inputs_and_multiple_outputs_work() {
        let alice = Wallet::new(); let bob = Wallet::new(); let mut chain = Blockchain::new();
        chain.add_genesis(&alice.address(), 100).unwrap();
        let genesis_id = chain.blocks[0].transactions[0].hash();
        let split = signed_spend(&alice, genesis_id, 0, vec![
            TransactionOutput { amount: 40, recipient_address: alice.address() },
            TransactionOutput { amount: 60, recipient_address: alice.address() },
        ]);
        mine_next(&mut chain, vec![split.clone()]).unwrap();
        let split_id = split.hash();
        let inputs = vec![
            TransactionInput { prev_tx_id: split_id, output_index: 0, signature: Signature { r: vec![], s: vec![] }, public_key: alice.public_key.clone() },
            TransactionInput { prev_tx_id: split_id, output_index: 1, signature: Signature { r: vec![], s: vec![] }, public_key: alice.public_key.clone() },
        ];
        let mut combine = Transaction::new(inputs, vec![
            TransactionOutput { amount: 25, recipient_address: bob.address() },
            TransactionOutput { amount: 75, recipient_address: alice.address() },
        ]);
        let digest = combine.signing_hash();
        for input in &mut combine.inputs { input.signature = sign(digest.as_bytes(), &alice.private_key); }
        mine_next(&mut chain, vec![combine]).unwrap();
        assert_eq!(chain.get_balance(&bob.address()), 25);
        assert_eq!(chain.get_balance(&alice.address()), 75);
    }

    #[test] fn transaction_value_must_be_conserved_exactly() {
        let alice = Wallet::new(); let bob = Wallet::new(); let mut chain = Blockchain::new();
        chain.add_genesis(&alice.address(), 100).unwrap();
        let txid = chain.blocks[0].transactions[0].hash();
        let tx = signed_spend(&alice, txid, 0, vec![TransactionOutput { amount: 99, recipient_address: bob.address() }]);
        assert!(chain.validate_transaction(&tx).is_err());
    }
    #[test] fn candidate_chain_with_different_genesis_is_rejected() {
        let alice = Wallet::new(); let bob = Wallet::new();
        let mut local = Blockchain::new(); local.add_genesis(&alice.address(), 100).unwrap();
        let mut foreign = Blockchain::new(); foreign.add_genesis(&bob.address(), 100).unwrap();
        mine_next(&mut foreign, vec![]).unwrap();
        assert!(local.consider_chain(foreign.blocks).is_err());
        assert_eq!(local.get_height(), 1);
    }

    #[test] fn longer_valid_chain_replaces_shorter_chain() {
        let alice = Wallet::new();
        let mut short = Blockchain::new(); short.add_genesis(&alice.address(), 100).unwrap();
        let mut long = Blockchain::from_blocks(short.blocks.clone()).unwrap();
        mine_next(&mut long, vec![]).unwrap();
        assert!(short.consider_chain(long.blocks.clone()).unwrap());
        assert_eq!(short.get_height(), 2);
        assert_eq!(short.get_tip_hash(), long.get_tip_hash());
    }
}
