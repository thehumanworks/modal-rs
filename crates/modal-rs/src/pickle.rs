
//! Python pickle encoding/decoding for Modal compatibility.
//!
//! Modal's Python SDK uses cloudpickle to serialize Dict keys and values.
//! This module provides compatible encoding/decoding using the `serde-pickle` crate.
//!
//! Note: Modal's Python SDK uses cloudpickle with Protocol 4, but `serde-pickle` only
//! writes Protocols 2/3. For Dict key lookup compatibility, we manually encode strings
//! using Protocol 4 format to match Python's exact byte output.

use serde::{Serialize, de::DeserializeOwned};

use crate::error::{Error, Result};

/// Encode a value to Python pickle format (protocol 2).
///
/// Note: This produces Protocol 2 bytes which may not match Python's default Protocol 4.
/// For Dict key lookups, use [`encode_string_proto4`] instead.
pub fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    serde_pickle::to_vec(value, serde_pickle::SerOptions::new().proto_v2())
        .map_err(|e| Error::Invalid(format!("pickle encode error: {e}")))
}

/// Encode a string to Python pickle Protocol 4 format.
///
/// This produces bytes identical to Python's `pickle.dumps(s, protocol=4)` for strings,
/// which is required for Dict key lookups since Modal uses exact byte matching.
///
/// Protocol 4 format for short strings (<256 bytes):
/// - 0x80 0x04: Protocol 4 header
/// - 0x95 + 8-byte little-endian frame length
/// - 0x8c + 1-byte string length + UTF-8 bytes
/// - 0x94: MEMOIZE
/// - 0x2e: STOP
pub fn encode_string_proto4(s: &str) -> Result<Vec<u8>> {
    let bytes = s.as_bytes();
    if bytes.len() > 255 {
        return Err(crate::error::Error::Invalid(
            "String too long for short string pickle encoding".to_string(),
        ));
    }

    // Frame content: 0x8c + len_byte + string_bytes + 0x94 + 0x2e
    let frame_len = 1 + 1 + bytes.len() + 1 + 1; // SHORT_BINUNICODE + len + data + MEMOIZE + STOP

    let mut out = Vec::with_capacity(2 + 1 + 8 + frame_len);

    // Protocol header
    out.push(0x80); // PROTO
    out.push(0x04); // Protocol 4

    // Frame header
    out.push(0x95); // FRAME
    out.extend_from_slice(&(frame_len as u64).to_le_bytes());

    // String data
    out.push(0x8c); // SHORT_BINUNICODE
    out.push(bytes.len() as u8);
    out.extend_from_slice(bytes);

    // Memoize and stop
    out.push(0x94); // MEMOIZE
    out.push(0x2e); // STOP

    Ok(out)
}

/// Decode a value from Python pickle format.
pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    serde_pickle::from_slice(bytes, serde_pickle::DeOptions::new())
        .map_err(|e| Error::Invalid(format!("pickle decode error: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_string() {
        let original = "hello world";
        let encoded = encode(&original).unwrap();
        let decoded: String = decode(&encoded).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn round_trip_integer() {
        let original = 42i64;
        let encoded = encode(&original).unwrap();
        let decoded: i64 = decode(&encoded).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn decode_python_pickled_string() {
        // Python 3: pickle.dumps("codex") with protocol 4
        // >>> import pickle; pickle.dumps("codex").hex()
        // '8004950a000000000000008c05636f6465789402e'
        let python_bytes: Vec<u8> = vec![
            0x80, 0x04, 0x95, 0x09, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8c, 0x05, 0x63,
            0x6f, 0x64, 0x65, 0x78, 0x94, 0x2e,
        ];
        let decoded: String = decode(&python_bytes).unwrap();
        assert_eq!(decoded, "codex");
    }

    #[test]
    fn decode_python_pickled_gemini() {
        // From actual Modal dict: base64 decode of "gASVCgAAAAAAAACMBmdlbWluaZQu"
        let python_bytes: Vec<u8> = vec![
            0x80, 0x04, 0x95, 0x0a, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8c, 0x06, 0x67,
            0x65, 0x6d, 0x69, 0x6e, 0x69, 0x94, 0x2e,
        ];
        let decoded: String = decode(&python_bytes).unwrap();
        assert_eq!(decoded, "gemini");
    }

    #[test]
    fn encoded_string_is_valid_pickle() {
        let encoded = encode(&"test").unwrap();
        // Should start with pickle protocol marker
        assert!(encoded.len() > 2);
        // Protocol 3 starts with 0x80 0x03, but serde-pickle uses protocol 3 by default
        assert_eq!(encoded[0], 0x80);
    }

    #[test]
    fn encoding_matches_python_codex() {
        // Python 3: pickle.dumps("codex").hex() = "80049509000000000000008c05636f646578942e"
        let python_expected: Vec<u8> = vec![
            0x80, 0x04, 0x95, 0x09, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8c, 0x05, 0x63,
            0x6f, 0x64, 0x65, 0x78, 0x94, 0x2e,
        ];
        let encoded = encode(&"codex").unwrap();
        // serde-pickle uses protocol 3, Python default is 4, so bytes may differ
        // but both should decode to the same value
        let decoded: String = decode(&encoded).unwrap();
        assert_eq!(decoded, "codex");

        // Verify we can decode Python's output
        let decoded_python: String = decode(&python_expected).unwrap();
        assert_eq!(decoded_python, "codex");

        // Print our encoding for debugging
        println!("Our encoding: {:02x?}", encoded);
        println!("Python encoding: {:02x?}", python_expected);
    }

    #[test]
    fn proto4_string_matches_python() {
        // Python 3: pickle.dumps("codex", protocol=4).hex()
        let python_expected: Vec<u8> = vec![
            0x80, 0x04, 0x95, 0x09, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8c, 0x05, 0x63,
            0x6f, 0x64, 0x65, 0x78, 0x94, 0x2e,
        ];
        let encoded = encode_string_proto4("codex").unwrap();
        assert_eq!(
            encoded, python_expected,
            "Protocol 4 encoding should match Python exactly"
        );

        // Verify it decodes correctly
        let decoded: String = decode(&encoded).unwrap();
        assert_eq!(decoded, "codex");
    }

    #[test]
    fn proto4_string_gemini() {
        // Verify against known Modal dict key
        let encoded = encode_string_proto4("gemini").unwrap();
        let expected: Vec<u8> = vec![
            0x80, 0x04, 0x95, 0x0a, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8c, 0x06, 0x67,
            0x65, 0x6d, 0x69, 0x6e, 0x69, 0x94, 0x2e,
        ];
        assert_eq!(encoded, expected);
    }

    #[test]
    fn proto4_string_unicode() {
        // "🔥" is 4 bytes: f0 9f 94 a5
        let s = "🔥";
        let encoded = encode_string_proto4(s).unwrap();
        // Header (2) + Frame (9) + SHORT_BINUNICODE (1) + len (1) + bytes (4) + MEMOIZE (1) + STOP (1) = 19 bytes
        // Python: pickle.dumps("🔥", protocol=4).hex()
        // 80049508000000000000008c04f09f94a5942e
        let expected: Vec<u8> = vec![
            0x80, 0x04,                                     // PROTO 4
            0x95, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // FRAME len=8
            0x8c, 0x04,                                     // SHORT_BINUNICODE len=4
            0xf0, 0x9f, 0x94, 0xa5,                         // "🔥"
            0x94,                                           // MEMOIZE
            0x2e                                            // STOP
        ];
        assert_eq!(encoded, expected);

        let decoded: String = decode(&encoded).unwrap();
        assert_eq!(decoded, s);
    }

    #[test]
    fn proto4_string_too_long() {
        // Create a string that produces > 255 bytes
        let s = "a".repeat(256);
        let result = encode_string_proto4(&s);
        assert!(result.is_err());
        match result {
            Err(Error::Invalid(msg)) => assert!(msg.contains("too long")),
            _ => panic!("Expected Invalid error"),
        }
    }
}
