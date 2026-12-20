use sha2::{Digest, Sha256};

const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

pub fn sha256_bytes(payload: &[u8]) -> [u8; 32] {
    let digest = Sha256::digest(payload);
    let mut output = [0u8; 32];
    output.copy_from_slice(&digest);
    output
}

pub fn encode_hex_32(digest: &[u8; 32]) -> String {
    let mut encoded = String::with_capacity(64);
    for byte in digest {
        encoded.push(HEX_DIGITS[(byte >> 4) as usize] as char);
        encoded.push(HEX_DIGITS[(byte & 0x0f) as usize] as char);
    }
    encoded
}

pub fn sha256_hex(payload: &[u8]) -> String {
    let digest = sha256_bytes(payload);
    encode_hex_32(&digest)
}

/// Decodes a 64-character ASCII hex SHA-256 digest (case-insensitive) into 32 raw bytes.
pub fn decode_hex_32(hex: &str) -> Option<[u8; 32]> {
    let bytes = hex.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (index, slot) in out.iter_mut().enumerate() {
        let high = hex_nibble(bytes[index * 2])?;
        let low = hex_nibble(bytes[index * 2 + 1])?;
        *slot = (high << 4) | low;
    }
    Some(out)
}

/// Constant-time equality comparison for equal-length byte slices.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (left, right) in a.iter().zip(b.iter()) {
        diff |= left ^ right;
    }
    diff == 0
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// SHA-256 padding. The GPU path hashes these blocks. The CPU path uses `sha2`.
pub fn sha256_padded_blocks(payload: &[u8]) -> Vec<u8> {
    let bit_length = (payload.len() as u64).saturating_mul(8);
    let mut padded = Vec::with_capacity(payload.len() + 72);
    padded.extend_from_slice(payload);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_length.to_be_bytes());
    padded
}

#[cfg(test)]
mod tests {
    use super::{
        constant_time_eq, decode_hex_32, encode_hex_32, sha256_bytes, sha256_hex,
        sha256_padded_blocks,
    };

    #[test]
    fn empty_payload_matches_the_known_digest() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn abc_matches_the_known_digest() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn decode_and_constant_time_eq_round_trip() {
        let digest = sha256_bytes(b"abc");
        let lower = encode_hex_32(&digest);
        let upper = lower.to_ascii_uppercase();
        assert_eq!(decode_hex_32(&lower), Some(digest));
        assert_eq!(decode_hex_32(&upper), Some(digest));
        assert_eq!(decode_hex_32("abcd"), None);
        assert_eq!(decode_hex_32(&"z".repeat(64)), None);
        assert!(constant_time_eq(&digest, &digest));
        let mut flipped = digest;
        flipped[31] ^= 1;
        assert!(!constant_time_eq(&digest, &flipped));
        assert!(!constant_time_eq(&digest, &digest[..31]));
    }

    #[test]
    fn padding_places_the_marker_and_bit_length() {
        let empty = sha256_padded_blocks(b"");
        assert_eq!(empty.len(), 64);
        assert_eq!(empty[0], 0x80);
        assert!(empty[1..56].iter().all(|byte| *byte == 0));
        assert_eq!(&empty[56..], &[0, 0, 0, 0, 0, 0, 0, 0]);

        let abc = sha256_padded_blocks(b"abc");
        assert_eq!(abc.len(), 64);
        assert_eq!(&abc[0..4], b"abc\x80");
        assert_eq!(abc[63], 24);
    }
}
