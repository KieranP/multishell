//! What trust answers are stored against and remote builds are named by.

use sha2::{Digest, Sha256};

/// The SHA-256 of `bytes` as sixty-four lowercase hex characters.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digest_is_lowercase_hex_sha256_of_the_bytes() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(&[0x00, 0x01, 0xff, 0xfe]),
            "5e90fe977790507860b03456633c9ad88ea951cd8a6620d3e37ca43c160c15ae"
        );
    }
}
