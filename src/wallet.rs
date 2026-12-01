use crate::ecdsa::{generate_keypair, PrivateKey, PublicKey};
use crate::hash::hash;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Wallet {
    pub private_key: PrivateKey,
    pub public_key: PublicKey,
}

impl Wallet {
    pub fn new() -> Self {
        let (private_key, public_key) = generate_keypair();
        Wallet { private_key, public_key }
    }

    pub fn from_private_key_hex(hex: &str) -> Result<Self, String> {
        let private_key = PrivateKey::from_hex(hex)?;
        let public_key = private_key.public_key();
        Ok(Wallet { private_key, public_key })
    }

    pub fn address(&self) -> String {
        let pubkey_hash = hash(self.public_key.as_bytes());
        pubkey_hash.as_hex()
    }

    pub fn private_key_hex(&self) -> String { self.private_key.as_hex() }
    pub fn public_key_hex(&self) -> String { self.public_key.as_hex() }
}

impl Default for Wallet {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wallet_address_is_valid_hash() {
        let wallet = Wallet::new();
        let addr = wallet.address();
        assert_eq!(addr.len(), 64); // 32 bytes * 2 hex chars
    }
}

#[cfg(test)]
mod more_tests {
    use super::*;

    #[test]
    fn two_new_wallets_have_different_addresses() {
        let w1 = Wallet::new();
        let w2 = Wallet::new();
        assert_ne!(w1.address(), w2.address(), "freshly generated wallets must not collide");
        assert_ne!(w1.private_key_hex(), w2.private_key_hex());
    }

    #[test]
    fn wallet_recovered_from_private_key_hex_matches_original() {
        let original = Wallet::new();
        let recovered = Wallet::from_private_key_hex(&original.private_key_hex())
            .expect("recovering a wallet from its own private key hex should succeed");
        assert_eq!(original.address(), recovered.address());
        assert_eq!(original.public_key_hex(), recovered.public_key_hex());
    }

    #[test]
    fn from_private_key_hex_rejects_garbage_input() {
        let result = Wallet::from_private_key_hex("not-valid-hex!!");
        assert!(result.is_err(), "non-hex input should fail to parse as a private key");
    }
}
