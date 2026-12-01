use crate::bigint::{BigInt, from_bytes_be, to_bytes_be, mod_inverse};
use crate::hash::hash;
use serde::{Deserialize, Serialize};

fn hex_to_bigint(s: &str) -> BigInt {
    let bytes = hex::decode(s).unwrap_or_default();
    from_bytes_be(&bytes)
}

fn curve_p() -> BigInt {
    hex_to_bigint("FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEFFFFFC2F")
}

fn curve_n() -> BigInt {
    hex_to_bigint("FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141")
}

fn generator() -> Point {
    Point {
        x: hex_to_bigint("79BE667EF9DCBBAC55A06295CE870B07029BFCDB2DCE28D959F2815B16F81798"),
        y: hex_to_bigint("483ADA7726A3C4655DA4FBFC0E1108A8FD17B448A68554199C47D08FFB10D4B8"),
    }
}

#[derive(Clone, Debug)]
pub struct Point {
    pub x: BigInt,
    pub y: BigInt,
}

impl Point {
    pub fn identity() -> Self { Point { x: BigInt::from(0u32), y: BigInt::from(0u32) } }
    pub fn is_identity(&self) -> bool { self.x == BigInt::from(0u32) && self.y == BigInt::from(0u32) }

    pub fn double(&self) -> Point {
        if self.is_identity() { return Point::identity(); }
        let p = curve_p();
        let three = BigInt::from(3u32);
        let two = BigInt::from(2u32);
        // Tangent slope at a point on y^2 = x^3 + 7 (secp256k1, a = 0):
        // lambda = 3*x^2 / (2*y)   -- the curve constant b=7 only appears in
        // the curve equation itself, never in this slope formula.
        let s = (&three * &self.x * &self.x) % &p;
        let denom = (&two * &self.y) % &p;
        let denom_inv = match mod_inverse(&denom, &p) {
            Some(v) => v,
            None => return Point::identity(),
        };
        let lambda = (&s * &denom_inv) % &p;
        let two_x_mod = (&two * &self.x) % &p;
        let x3 = if (&lambda * &lambda) >= two_x_mod {
            (&lambda * &lambda - &two_x_mod) % &p
        } else {
            (&lambda * &lambda + &p - two_x_mod) % &p
        };
        let x_minus_x3 = if self.x >= x3 { &self.x - &x3 } else { &p + &self.x - &x3 };
        let term = (&lambda * &x_minus_x3) % &p;
        let y3 = if term >= self.y { (&term - &self.y) % &p } else { (&term + &p - &self.y) % &p };
        Point { x: x3, y: y3 }
    }

    pub fn add(&self, other: &Point) -> Point {
        if self.is_identity() { return other.clone(); }
        if other.is_identity() { return self.clone(); }
        let p = curve_p();
        if self.x == other.x {
            if self.y == other.y { return self.double(); } else { return Point::identity(); }
        }
        let dy = if other.y >= self.y { &other.y - &self.y } else { &p + &other.y - &self.y };
        let dx = if other.x >= self.x { &other.x - &self.x } else { &p + &other.x - &self.x };
        let denom_inv = match mod_inverse(&dx, &p) {
            Some(v) => v,
            None => return Point::identity(),
        };
        let lambda = (&dy * &denom_inv) % &p;
        let lambda_sq = (&lambda * &lambda) % &p;
        let sum_x = (&self.x + &other.x) % &p;
        let x3 = if lambda_sq >= sum_x { (&lambda_sq - &sum_x) % &p } else { (&lambda_sq + &p - sum_x) % &p };
        let x_minus_x3 = if self.x >= x3 { &self.x - &x3 } else { &p + &self.x - &x3 };
        let term = (&lambda * &x_minus_x3) % &p;
        let y3 = if term >= self.y { (&term - &self.y) % &p } else { (&term + &p - &self.y) % &p };
        Point { x: x3, y: y3 }
    }

    pub fn scalar_mult(&self, scalar: &BigInt) -> Point {
        if scalar == &BigInt::from(0u32) { return Point::identity(); }
        let bytes = to_bytes_be(scalar, 32);
        let mut result = Point::identity();
        // Double-and-add, most-significant bit first.
        for byte in bytes.iter() {
            for bit in (0..8).rev() {
                result = result.double();
                if (byte >> bit) & 1 == 1 {
                    result = result.add(self);
                }
            }
        }
        result
    }

    pub fn to_uncompressed(&self) -> Vec<u8> {
        let mut result = vec![0x04];
        result.extend(to_bytes_be(&self.x, 32));
        result.extend(to_bytes_be(&self.y, 32));
        result
    }

    pub fn is_on_curve(&self) -> bool {
        if self.is_identity() { return false; }
        let p = curve_p();
        if self.x < BigInt::from(0u32) || self.x >= p || self.y < BigInt::from(0u32) || self.y >= p {
            return false;
        }
        let lhs = (&self.y * &self.y) % &p;
        let rhs = ((&self.x * &self.x * &self.x) + BigInt::from(7u32)) % &p;
        lhs == rhs
    }

    pub fn from_uncompressed(data: &[u8]) -> Result<Self, String> {
        if data.len() != 65 || data[0] != 0x04 { return Err("Invalid uncompressed secp256k1 public key encoding".to_string()); }
        let point = Point { x: from_bytes_be(&data[1..33]), y: from_bytes_be(&data[33..65]) };
        if !point.is_on_curve() { return Err("Public key point is not on secp256k1".to_string()); }
        Ok(point)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublicKey(Vec<u8>);

impl PublicKey {
    pub fn new(point: &Point) -> Self { PublicKey(point.to_uncompressed()) }
    pub fn to_point(&self) -> Result<Point, String> { Point::from_uncompressed(&self.0) }
    pub fn as_bytes(&self) -> &[u8] { &self.0 }
    pub fn as_hex(&self) -> String { hex::encode(&self.0) }
    pub fn from_hex(s: &str) -> Result<Self, String> {
        let bytes = hex::decode(s).map_err(|e| e.to_string())?;
        Point::from_uncompressed(&bytes)?;
        Ok(PublicKey(bytes))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrivateKey(Vec<u8>);

impl PrivateKey {
    fn new(scalar: &BigInt) -> Self { PrivateKey(to_bytes_be(scalar, 32)) }
    pub fn to_scalar(&self) -> BigInt { from_bytes_be(&self.0) }
    pub fn public_key(&self) -> PublicKey {
        let scalar = self.to_scalar();
        let point = generator().scalar_mult(&scalar);
        PublicKey::new(&point)
    }
    pub fn as_hex(&self) -> String { hex::encode(&self.0) }
    pub fn from_hex(s: &str) -> Result<Self, String> {
        let bytes = hex::decode(s).map_err(|e| e.to_string())?;
        if bytes.len() != 32 { return Err("Private key must be exactly 32 bytes".into()); }
        let scalar = from_bytes_be(&bytes);
        if scalar == BigInt::from(0u32) || scalar >= curve_n() {
            return Err("Private key scalar is outside the valid secp256k1 range".into());
        }
        Ok(PrivateKey(bytes))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Signature {
    pub r: Vec<u8>,
    pub s: Vec<u8>,
}

/// Draw a uniformly random scalar in [1, n-1] directly from the operating
/// system's cryptographically secure random source.
fn random_scalar(n: &BigInt) -> BigInt {
    loop {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).expect("operating-system random source unavailable");
        let candidate = from_bytes_be(&bytes);
        if candidate != BigInt::from(0u32) && &candidate < n {
            return candidate;
        }
    }
}

pub fn generate_keypair() -> (PrivateKey, PublicKey) {
    let n = curve_n();
    let scalar = random_scalar(&n);
    let private_key = PrivateKey::new(&scalar);
    let public_key = private_key.public_key();
    (private_key, public_key)
}

pub fn sign(message: &[u8], private_key: &PrivateKey) -> Signature {
    let d = private_key.to_scalar();
    let n = curve_n();
    if d == BigInt::from(0u32) || d >= n {
        return Signature { r: vec![], s: vec![] };
    }
    let msg_hash = hash(message);
    let z = from_bytes_be(msg_hash.as_bytes()) % &n;
    let g = generator();

    loop {
        let k = random_scalar(&n);
        let r_point = g.scalar_mult(&k);
        let r = &r_point.x % &n;
        if r == BigInt::from(0u32) { continue; }
        let k_inv = match mod_inverse(&k, &n) {
            Some(v) => v,
            None => continue,
        };
        let rd = (&r * &d) % &n;
        let z_plus_rd = (&z + &rd) % &n;
        let s = (&k_inv * &z_plus_rd) % &n;
        if s == BigInt::from(0u32) { continue; }
        let two = BigInt::from(2u32);
        let half_n = &n / &two;
        let normalized_s = if s > half_n { &n - &s } else { s };
        return Signature { r: to_bytes_be(&r, 32), s: to_bytes_be(&normalized_s, 32) };
    }
}

pub fn verify(message: &[u8], signature: &Signature, public_key: &PublicKey) -> bool {
    if signature.r.len() != 32 || signature.s.len() != 32 { return false; }
    let r = from_bytes_be(&signature.r);
    let s = from_bytes_be(&signature.s);
    let n = curve_n();
    if r == BigInt::from(0u32) || s == BigInt::from(0u32) { return false; }
    if r >= n || s >= n { return false; }
    // Enforce canonical low-S signatures to eliminate the simple ECDSA
    // signature-malleability variant (s and n-s otherwise both verify).
    let two = BigInt::from(2u32);
    if s > (&n / &two) { return false; }
    let msg_hash = hash(message);
    let z = from_bytes_be(msg_hash.as_bytes()) % &n;
    let s_inv = match mod_inverse(&s, &n) { Some(inv) => inv, None => return false };
    let u1 = (&z * &s_inv) % &n;
    let u2 = (&r * &s_inv) % &n;
    let pubkey_point = match public_key.to_point() { Ok(p) if p.is_on_curve() => p, _ => return false };
    let g = generator();
    let p1 = g.scalar_mult(&u1);
    let p2 = pubkey_point.scalar_mult(&u2);
    let result_point = p1.add(&p2);
    if result_point.is_identity() { return false; }
    (&result_point.x % &n) == r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generator_is_on_curve() {
        let g = generator();
        let p = curve_p();
        let y2 = (&g.y * &g.y) % &p;
        let x3_plus_7 = (&g.x * &g.x * &g.x + BigInt::from(7u32)) % &p;
        assert_eq!(y2, x3_plus_7);
    }

    #[test]
    fn doubling_matches_addition_and_stays_on_curve() {
        let g = generator();
        let p = curve_p();
        let via_add = g.add(&g);
        let via_double = g.double();
        assert_eq!(via_add.x, via_double.x);
        assert_eq!(via_add.y, via_double.y);
        let y2 = (&via_double.y * &via_double.y) % &p;
        let x3_plus_7 = (&via_double.x * &via_double.x * &via_double.x + BigInt::from(7u32)) % &p;
        assert_eq!(y2, x3_plus_7);
    }

    #[test]
    fn scalar_mult_matches_repeated_addition() {
        let g = generator();
        let three_via_mult = g.scalar_mult(&BigInt::from(3u32));
        let three_via_add = g.add(&g).add(&g);
        assert_eq!(three_via_mult.x, three_via_add.x);
        assert_eq!(three_via_mult.y, three_via_add.y);
    }

    #[test]
    fn private_scalar_one_derives_the_curve_generator() {
        let key = PrivateKey::from_hex(&format!("{}01", "00".repeat(31))).unwrap();
        let expected = concat!(
            "04",
            "79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798",
            "483ada7726a3c4655da4fbfc0e1108a8fd17b448a68554199c47d08ffb10d4b8"
        );
        assert_eq!(key.public_key().as_hex(), expected);
    }

    #[test]
    fn keypair_roundtrip_sign_verify() {
        let (sk, pk) = generate_keypair();
        let msg = b"hello toybit";
        let sig = sign(msg, &sk);
        assert!(verify(msg, &sig, &pk));
    }

    #[test]
    fn verify_fails_on_tampered_message() {
        let (sk, pk) = generate_keypair();
        let msg = b"original message";
        let sig = sign(msg, &sk);
        assert!(verify(msg, &sig, &pk));
        let tampered = b"tampered message";
        assert!(!verify(tampered, &sig, &pk));
    }

    #[test]
    fn verify_fails_on_tampered_signature() {
        let (sk, pk) = generate_keypair();
        let msg = b"original message";
        let mut sig = sign(msg, &sk);
        sig.s[0] ^= 0xFF;
        assert!(!verify(msg, &sig, &pk));
    }

    #[test]
    fn verify_fails_on_wrong_key() {
        let (sk_a, _pk_a) = generate_keypair();
        let (_sk_b, pk_b) = generate_keypair();
        let msg = b"message";
        let sig = sign(msg, &sk_a);
        assert!(!verify(msg, &sig, &pk_b));
    }

    #[test]
    fn verify_rejects_zero_signature() {
        let (_sk, pk) = generate_keypair();
        let zero_sig = Signature { r: vec![0u8; 32], s: vec![0u8; 32] };
        assert!(!verify(b"test message", &zero_sig, &pk));
    }

    #[test]
    fn private_key_parser_rejects_wrong_length_and_zero() {
        assert!(PrivateKey::from_hex("01").is_err());
        assert!(PrivateKey::from_hex(&"00".repeat(32)).is_err());
        assert!(PrivateKey::from_hex("FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141").is_err());
    }

    #[test]
    fn public_key_parser_rejects_off_curve_point() {
        let mut encoded = vec![0x04];
        encoded.extend(vec![0u8; 64]);
        assert!(PublicKey::from_hex(&hex::encode(encoded)).is_err());
    }

    #[test]
    fn high_s_signature_variant_is_rejected() {
        let (sk, pk) = generate_keypair();
        let mut sig = sign(b"malleability test", &sk);
        let s = from_bytes_be(&sig.s);
        let high_s = &curve_n() - &s;
        sig.s = to_bytes_be(&high_s, 32);
        assert!(!verify(b"malleability test", &sig, &pk));
    }

    #[test]
    fn signatures_are_low_s() {
        let (sk, pk) = generate_keypair();
        let sig = sign(b"low-s test", &sk);
        let s = from_bytes_be(&sig.s);
        let two = BigInt::from(2u32);
        assert!(s <= (&curve_n() / &two));
        assert!(verify(b"low-s test", &sig, &pk));
    }

}


