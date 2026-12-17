//! Deterministic, dependency-free hashing used for input and config identity.
//!
//! FNV-1a (128-bit). This is a reproducibility checksum, not a cryptographic
//! digest: it is stable across platforms and Rust versions, which is what the
//! manifests need.

const FNV_OFFSET: u128 = 0x6c62272e07bb014262b821756295c58d;
const FNV_PRIME: u128 = 0x0000000001000000000000000000013b;

#[derive(Debug, Clone)]
pub struct Fnv128 {
    state: u128,
    len: u64,
}

impl Default for Fnv128 {
    fn default() -> Self {
        Self::new()
    }
}

impl Fnv128 {
    pub fn new() -> Self {
        Self {
            state: FNV_OFFSET,
            len: 0,
        }
    }

    pub fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.state ^= *b as u128;
            self.state = self.state.wrapping_mul(FNV_PRIME);
            self.len += 1;
        }
    }

    /// Length-prefixed write so that concatenating fields cannot collide.
    pub fn write_tagged(&mut self, tag: u8, bytes: &[u8]) {
        self.write(&[tag]);
        self.write(&(bytes.len() as u64).to_le_bytes());
        self.write(bytes);
    }

    pub fn write_u64(&mut self, v: u64) {
        self.write(&v.to_le_bytes());
    }

    pub fn write_f32(&mut self, v: f32) {
        // Canonicalise -0.0 to 0.0 so that hashing is stable under sign flips
        // that do not change the value.
        let v = if v == 0.0 { 0.0 } else { v };
        self.write(&v.to_bits().to_le_bytes());
    }

    pub fn finish(&self) -> u128 {
        self.state
    }

    pub fn hex(&self) -> String {
        format!("fnv1a128:{:032x}", self.state)
    }

    pub fn byte_len(&self) -> u64 {
        self.len
    }
}

pub fn hash_bytes(bytes: &[u8]) -> String {
    let mut h = Fnv128::new();
    h.write(bytes);
    h.hex()
}

pub fn hash_str(s: &str) -> String {
    hash_bytes(s.as_bytes())
}
