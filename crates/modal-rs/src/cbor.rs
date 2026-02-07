//! CBOR encoding/decoding for Modal compatibility.
//!
//! Modal's non-Python SDKs (Go/JS) use CBOR as the primary argument/result encoding
//! format when invoking functions.
//!
//! This module provides thin `serde_cbor` wrappers with consistent error mapping.

use serde::{Serialize, de::DeserializeOwned};

use crate::error::{Error, Result};

/// Encode a value to CBOR bytes.
pub fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    serde_cbor::to_vec(value).map_err(|e| Error::Invalid(format!("cbor encode error: {e}")))
}

/// Decode a value from CBOR bytes.
pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    serde_cbor::from_slice(bytes).map_err(|e| Error::Invalid(format!("cbor decode error: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_basic_types() {
        let payload = (
            vec![1_i64, 2_i64, 3_i64],
            std::collections::HashMap::<String, i64>::new(),
        );
        let encoded = encode(&payload).unwrap();
        let decoded: (Vec<i64>, std::collections::HashMap<String, i64>) = decode(&encoded).unwrap();
        assert_eq!(decoded.0, vec![1, 2, 3]);
        assert!(decoded.1.is_empty());
    }
}
