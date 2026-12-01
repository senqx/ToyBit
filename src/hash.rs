//! BLAKE2s-256 implemented directly from RFC 7693 (no cryptographic crate).
use serde::{Deserialize, Serialize};

const IV: [u32; 8] = [
    0x6A09E667, 0xBB67AE85, 0x3C6EF372, 0xA54FF53A,
    0x510E527F, 0x9B05688C, 0x1F83D9AB, 0x5BE0CD19,
];
const SIGMA: [[usize; 16]; 10] = [
    [0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15],
    [14,10,4,8,9,15,13,6,1,12,0,2,11,7,5,3],
    [11,8,12,0,5,2,15,13,10,14,3,6,7,1,9,4],
    [7,9,3,1,13,12,11,14,2,6,5,10,4,0,15,8],
    [9,0,5,7,2,4,10,15,14,1,11,12,6,8,3,13],
    [2,12,6,10,0,11,8,3,4,13,7,5,15,14,1,9],
    [12,5,1,15,14,13,4,10,0,7,6,3,9,2,8,11],
    [13,11,7,14,12,1,3,9,5,0,15,4,8,6,2,10],
    [6,15,14,9,11,3,0,8,12,2,13,7,1,4,10,5],
    [10,2,8,4,7,6,1,5,15,11,9,14,3,12,13,0],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ToyHash([u8; 32]);
impl ToyHash {
    pub fn as_bytes(&self) -> &[u8] { &self.0 }
    pub fn as_hex(&self) -> String { hex::encode(self.0) }
    pub fn from_hex(s: &str) -> Result<Self, String> {
        let bytes = hex::decode(s).map_err(|e| e.to_string())?;
        if bytes.len() != 32 { return Err("Hash must be exactly 32 bytes".into()); }
        let mut out = [0u8; 32]; out.copy_from_slice(&bytes); Ok(Self(out))
    }
}
impl std::fmt::Display for ToyHash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "{}", self.as_hex()) }
}
impl From<[u8; 32]> for ToyHash { fn from(bytes: [u8; 32]) -> Self { Self(bytes) } }
impl AsRef<[u8]> for ToyHash { fn as_ref(&self) -> &[u8] { &self.0 } }

/// Small buffered interface retained for callers; the complete message is
/// processed in 64-byte blocks when finalized.
pub struct Hasher { buffer: Vec<u8> }
impl Hasher {
    pub fn new() -> Self { Self { buffer: Vec::new() } }
    pub fn update(&mut self, data: &[u8]) { self.buffer.extend_from_slice(data); }
    pub fn finalize(self) -> ToyHash { blake2s_256(&self.buffer) }
}
impl Default for Hasher { fn default() -> Self { Self::new() } }

fn g(v: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize, x: u32, y: u32) {
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(12);
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
    v[d] = (v[d] ^ v[a]).rotate_right(8);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(7);
}

fn compress(h: &mut [u32; 8], block: &[u8; 64], count: u64, last: bool) {
    let mut m = [0u32; 16];
    for (i, chunk) in block.chunks_exact(4).enumerate() {
        m[i] = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    let mut v = [0u32; 16];
    v[..8].copy_from_slice(h); v[8..].copy_from_slice(&IV);
    v[12] ^= count as u32; v[13] ^= (count >> 32) as u32;
    if last { v[14] = !v[14]; }
    for s in SIGMA.iter() {
        g(&mut v,0,4,8,12,m[s[0]],m[s[1]]);
        g(&mut v,1,5,9,13,m[s[2]],m[s[3]]);
        g(&mut v,2,6,10,14,m[s[4]],m[s[5]]);
        g(&mut v,3,7,11,15,m[s[6]],m[s[7]]);
        g(&mut v,0,5,10,15,m[s[8]],m[s[9]]);
        g(&mut v,1,6,11,12,m[s[10]],m[s[11]]);
        g(&mut v,2,7,8,13,m[s[12]],m[s[13]]);
        g(&mut v,3,4,9,14,m[s[14]],m[s[15]]);
    }
    for i in 0..8 { h[i] ^= v[i] ^ v[i + 8]; }
}

pub fn blake2s_256(data: &[u8]) -> ToyHash {
    let mut h = IV;
    // fanout=1, depth=1, digest length=32, key length=0
    h[0] ^= 0x0101_0020;
    if data.is_empty() {
        compress(&mut h, &[0u8; 64], 0, true);
    } else {
        let chunks = data.chunks(64);
        let count = chunks.len();
        for (i, chunk) in chunks.enumerate() {
            let mut block = [0u8; 64]; block[..chunk.len()].copy_from_slice(chunk);
            compress(&mut h, &block, ((i * 64) + chunk.len()) as u64, i + 1 == count);
        }
    }
    let mut out = [0u8; 32];
    for i in 0..8 { out[i*4..i*4+4].copy_from_slice(&h[i].to_le_bytes()); }
    ToyHash(out)
}

pub fn hash(data: &[u8]) -> ToyHash { blake2s_256(data) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn blake2s_empty_vector() {
        assert_eq!(hash(b"").as_hex(), "69217a3079908094e11121d042354a7c1f55b6482ca1a51e1b250dfd1ed0eef9");
    }
    #[test] fn blake2s_abc_vector() {
        assert_eq!(hash(b"abc").as_hex(), "508c5e8c327c14e2e1a72ba34eeb452f37458b209ed63a294d999b4c86675982");
    }
    #[test] fn blake2s_block_boundary_vectors() {
        let input64: Vec<u8> = (0..64).collect();
        let input65: Vec<u8> = (0..65).collect();
        assert_eq!(hash(&input64).as_hex(), "56f34e8b96557e90c1f24b52d0c89d51086acf1b00f634cf1dde9233b8eaaa3e");
        assert_eq!(hash(&input65).as_hex(), "1b53ee94aaf34e4b159d48de352c7f0661d0a40edff95a0b1639b4090e974472");
    }
    #[test] fn streaming_interface_matches_one_shot() {
        let mut h = Hasher::new(); h.update(b"a"); h.update(b"bc");
        assert_eq!(h.finalize(), hash(b"abc"));
    }
    #[test] fn from_hex_rejects_wrong_length() { assert!(ToyHash::from_hex("abcd").is_err()); }
}
