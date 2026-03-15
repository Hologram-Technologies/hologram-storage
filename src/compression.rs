use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

use crate::error::StorageError;

/// Deterministic compression/decompression using deflate.
#[derive(Debug, Default)]
pub struct NativeCompression;

impl NativeCompression {
    pub fn new() -> Self {
        Self
    }

    /// Compress data. Deterministic: same input always produces same output.
    pub fn compress(&self, data: &[u8]) -> Result<Vec<u8>, StorageError> {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder
            .write_all(data)
            .map_err(|e| StorageError::CompressionFailed {
                detail: e.to_string(),
            })?;
        encoder
            .finish()
            .map_err(|e| StorageError::CompressionFailed {
                detail: e.to_string(),
            })
    }

    /// Decompress data. Returns error on invalid/partial input.
    pub fn decompress(&self, data: &[u8]) -> Result<Vec<u8>, StorageError> {
        let mut decoder = DeflateDecoder::new(data);
        let mut result = Vec::new();
        decoder
            .read_to_end(&mut result)
            .map_err(|e| StorageError::DecompressionFailed {
                detail: e.to_string(),
            })?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let compressor = NativeCompression::new();
        let data = b"Hello, world! This is a test of compression.";
        let compressed = compressor.compress(data).unwrap();
        let decompressed = compressor.decompress(&compressed).unwrap();
        assert_eq!(decompressed, data);
    }

    #[test]
    fn deterministic() {
        let compressor = NativeCompression::new();
        let data = b"deterministic input";
        let c1 = compressor.compress(data).unwrap();
        let c2 = compressor.compress(data).unwrap();
        assert_eq!(c1, c2);
    }

    #[test]
    fn empty_data() {
        let compressor = NativeCompression::new();
        let compressed = compressor.compress(b"").unwrap();
        let decompressed = compressor.decompress(&compressed).unwrap();
        assert!(decompressed.is_empty());
    }

    #[test]
    fn large_data() {
        let compressor = NativeCompression::new();
        let data: Vec<u8> = (0..1_000_000).map(|i| (i % 256) as u8).collect();
        let compressed = compressor.compress(&data).unwrap();
        let decompressed = compressor.decompress(&compressed).unwrap();
        assert_eq!(decompressed, data);
    }

    #[test]
    fn recompression() {
        let compressor = NativeCompression::new();
        let original = b"compress me twice";
        let first = compressor.compress(original).unwrap();
        let second = compressor.compress(&first).unwrap();
        let dec_second = compressor.decompress(&second).unwrap();
        let dec_first = compressor.decompress(&dec_second).unwrap();
        assert_eq!(dec_first, original);
    }

    #[test]
    fn invalid_data_returns_error() {
        let compressor = NativeCompression::new();
        let result = compressor.decompress(&[0xFF, 0xFF, 0xFF, 0xFF]);
        assert!(result.is_err());
    }

    #[test]
    fn binary_data_roundtrip() {
        let compressor = NativeCompression::new();
        let data: Vec<u8> = (0..=255u8).collect();
        let compressed = compressor.compress(&data).unwrap();
        let decompressed = compressor.decompress(&compressed).unwrap();
        assert_eq!(decompressed, data);
    }

    #[test]
    fn compression_does_not_corrupt() {
        let compressor = NativeCompression::new();
        let data = vec![42u8; 10000];
        let compressed = compressor.compress(&data).unwrap();
        let decompressed = compressor.decompress(&compressed).unwrap();
        assert_eq!(decompressed.len(), data.len());
        assert_eq!(decompressed, data);
    }
}
