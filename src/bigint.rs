use num_bigint::BigUint;

pub type BigInt = BigUint;

pub fn from_bytes_be(bytes: &[u8]) -> BigInt {
    BigUint::from_bytes_be(bytes)
}

pub fn to_bytes_be(n: &BigInt, len: usize) -> Vec<u8> {
    let bytes = n.to_bytes_be();
    if bytes.len() < len {
        let mut padded = vec![0; len - bytes.len()];
        padded.extend(bytes);
        padded
    } else if bytes.len() > len {
        bytes[bytes.len() - len..].to_vec()
    } else {
        bytes
    }
}

pub fn mod_inverse(a: &BigInt, m: &BigInt) -> Option<BigInt> {
    if a == &BigInt::from(0u32) { return None; }

    // Extended Euclidean algorithm, keeping the Bezout coefficient `s`
    // reduced mod `m` at every step (BigUint has no sign, so we track
    // "negative" values as their positive residue mod m instead).
    let a_mod = a % m;
    let (mut old_r, mut r) = (a_mod, m.clone());
    let (mut old_s, mut s) = (BigInt::from(1u32), BigInt::from(0u32));

    while r != BigInt::from(0u32) {
        let quotient = &old_r / &r;

        let new_r = &old_r - &quotient * &r;
        old_r = r;
        r = new_r;

        // new_s = old_s - quotient * s, reduced mod m (all values kept in [0, m)).
        let qs_mod = (&quotient * &s) % m;
        let new_s = if old_s >= qs_mod {
            (&old_s - &qs_mod) % m
        } else {
            (m + &old_s - qs_mod) % m
        };
        old_s = s;
        s = new_s;
    }

    if old_r == BigInt::from(1u32) {
        Some(old_s % m)
    } else {
        None
    }
}
