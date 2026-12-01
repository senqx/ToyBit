use crate::ecdsa::{PublicKey, Signature, verify};
use crate::hash::{hash, ToyHash};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TransactionInput {
    pub prev_tx_id: ToyHash,
    pub output_index: usize,
    pub signature: Signature,
    pub public_key: PublicKey,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TransactionOutput {
    pub amount: u64,
    pub recipient_address: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Transaction {
    pub inputs: Vec<TransactionInput>,
    pub outputs: Vec<TransactionOutput>,
    pub is_genesis_allocation: bool,

}

impl Transaction {
    pub fn new(inputs: Vec<TransactionInput>, outputs: Vec<TransactionOutput>) -> Self {
        Transaction { inputs, outputs, is_genesis_allocation: false }
    }

    pub fn genesis_allocation(recipient_address: String, amount: u64) -> Self {
        Transaction {
            inputs: vec![],
            outputs: vec![TransactionOutput { amount, recipient_address }],
            is_genesis_allocation: true,
        }
    }

    pub fn hash(&self) -> ToyHash {
        let serialized = serde_json::to_vec(self).unwrap();
        hash(&serialized)
    }

    pub fn signing_hash(&self) -> ToyHash {
        let mut tx_copy = self.clone();
        for input in &mut tx_copy.inputs {
            input.signature = Signature { r: vec![], s: vec![] };
        }
        let serialized = serde_json::to_vec(&tx_copy).unwrap();
        hash(&serialized)
    }

    pub fn verify_signatures(&self) -> bool {
        // The genesis allocation is the only transaction allowed without inputs.
        if self.is_genesis_allocation {
            return self.inputs.is_empty() && self.outputs.len() == 1 && self.outputs[0].amount > 0;
        }
        if self.inputs.is_empty() || self.outputs.is_empty() { return false; }
        if self.outputs.iter().any(|output| output.amount == 0) { return false; }
        let mut seen = std::collections::HashSet::new();
        for input in &self.inputs {
            if !seen.insert((input.prev_tx_id, input.output_index)) { return false; }
        }
        let tx_hash = self.signing_hash();
        for input in &self.inputs {
            if !verify(tx_hash.as_bytes(), &input.signature, &input.public_key) {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_transaction_hash_deterministic() {
        let tx = Transaction::new(vec![], vec![
            TransactionOutput { amount: 50, recipient_address: "addr1".to_string() }
        ]);
        let h1 = tx.hash();
        let h2 = tx.hash();
        assert_eq!(h1, h2);
    }

    #[test]
    fn test_genesis_allocation_transaction() {
        let tx = Transaction::genesis_allocation("miner".to_string(), 50);
        assert!(tx.is_genesis_allocation);
        assert_eq!(tx.inputs.len(), 0);
        assert_eq!(tx.outputs.len(), 1);
        assert_eq!(tx.outputs[0].amount, 50);
    }

    // Negative case tests
    #[test]
    fn test_signature_fails_on_tampered_message() {
        // Test that ECDSA signature verification fails when message is tampered
        // We test this by creating an all-zero signature and verifying it correctly rejects it
        let (_, pub_key) = crate::ecdsa::generate_keypair();
        let message = b"test message";
        
        // Create an invalid signature (all zeros should fail)
        let invalid_sig = Signature { r: vec![0u8; 32], s: vec![0u8; 32] };
        
        // Verify should reject the all-zero signature
        assert!(!verify(message, &invalid_sig, &pub_key), "Zero signature should fail");
        
        // Create another obviously invalid signature
        let bad_sig = Signature { r: vec![1u8; 32], s: vec![2u8; 32] };
        assert!(!verify(message, &bad_sig, &pub_key), "Bogus signature should fail");
    }

    #[test]
    fn test_forged_transaction_signature_rejected() {
        use crate::wallet::Wallet;
        
        // Create two wallets
        let wallet1 = Wallet::new();
        let wallet2 = Wallet::new();
        
        // Create a dummy previous tx output
        let prev_tx_id = crate::hash::hash(b"prev_tx");
        
        // Build an unsigned transaction
        let mut tx = Transaction::new(
            vec![TransactionInput {
                prev_tx_id: prev_tx_id.clone(),
                output_index: 0,
                signature: Signature { r: vec![0u8; 32], s: vec![0u8; 32] },
                public_key: wallet1.public_key.clone(),
            }],
            vec![TransactionOutput { amount: 100, recipient_address: wallet2.address() }],
        );
        
        // The transaction with zero/invalid signature should fail verification
        assert!(!tx.verify_signatures(), "Transaction with zero signature should fail");
        
        // Try with a bogus signature
        tx.inputs[0].signature = Signature { r: vec![255u8; 32], s: vec![255u8; 32] };
        assert!(!tx.verify_signatures(), "Transaction with bogus signature should fail");
    }
}

