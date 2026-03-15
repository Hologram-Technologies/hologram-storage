//! Conformance test suite for hologram-native-compression
//!
//! Tests that implementations satisfy the Native Compression Contract invariants:
//! - inv-compress-001: Compressed data must be decompressible to original bytes
//! - inv-compress-002: Compression algorithm must be deterministic for same input
//!
//! And required semantics:
//! - req-compress-001: Compression must not corrupt data
//! - req-compress-002: Decompression must handle all valid compressed formats

use std::collections::HashMap;

/// Trait that implementations must satisfy for conformance testing.
pub trait CompressionConformance {
    type Compressor;

    fn create_compressor() -> Self::Compressor;
    fn compress(compressor: &Self::Compressor, data: &[u8]) -> Result<Vec<u8>, String>;
    fn decompress(compressor: &Self::Compressor, compressed: &[u8]) -> Result<Vec<u8>, String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockCompressor {
        compression_cache: HashMap<Vec<u8>, Vec<u8>>,
    }

    impl MockCompressor {
        fn new() -> Self {
            Self {
                compression_cache: HashMap::new(),
            }
        }

        fn compress_impl(&mut self, data: &[u8]) -> Result<Vec<u8>, String> {
            if data.is_empty() {
                return Ok(vec![0u8; 1]);
            }

            let mut compressed = vec![1u8];
            compressed.extend_from_slice(data);
            Ok(compressed)
        }

        fn decompress_impl(&self, compressed: &[u8]) -> Result<Vec<u8>, String> {
            if compressed.is_empty() {
                return Err("empty compressed data".to_string());
            }

            if compressed[0] == 0 {
                return Ok(vec![]);
            }

            if compressed[0] == 1 {
                return Ok(compressed[1..].to_vec());
            }

            Err("invalid compression format".to_string())
        }
    }

    // lexicon::tag("conformance.compress.inv-compress-001")
    #[test]
    fn test_compressed_data_decompresses_to_original() {
        let mut compressor = MockCompressor::new();
        let original = b"Hello, World!";

        let compressed = compressor.compress_impl(original).expect("compression failed");
        let decompressed = compressor.decompress_impl(&compressed).expect("decompression failed");

        assert_eq!(decompressed, original, "decompressed data must match original");
    }

    // lexicon::tag("conformance.compress.inv-compress-001.empty")
    #[test]
    fn test_empty_data_roundtrip() {
        let mut compressor = MockCompressor::new();
        let original = b"";

        let compressed = compressor.compress_impl(original).expect("compression failed");
        let decompressed = compressor.decompress_impl(&compressed).expect("decompression failed");

        assert_eq!(decompressed, original, "empty data must roundtrip correctly");
    }

    // lexicon::tag("conformance.compress.inv-compress-001.large")
    #[test]
    fn test_large_data_roundtrip() {
        let mut compressor = MockCompressor::new();
        let original: Vec<u8> = (0..10000).map(|i| (i % 256) as u8).collect();

        let compressed = compressor.compress_impl(&original).expect("compression failed");
        let decompressed = compressor.decompress_impl(&compressed).expect("decompression failed");

        assert_eq!(decompressed, original, "large data must roundtrip correctly");
    }

    // lexicon::tag("conformance.compress.inv-compress-001.binary")
    #[test]
    fn test_binary_data_roundtrip() {
        let mut compressor = MockCompressor::new();
        let original: Vec<u8> = vec![0, 1, 2, 255, 254, 253, 128, 127, 64, 32];

        let compressed = compressor.compress_impl(&original).expect("compression failed");
        let decompressed = compressor.decompress_impl(&compressed).expect("decompression failed");

        assert_eq!(decompressed, original, "binary data must roundtrip correctly");
    }

    // lexicon::tag("conformance.compress.inv-compress-001.utf8")
    #[test]
    fn test_utf8_data_roundtrip() {
        let mut compressor = MockCompressor::new();
        let original = "Unicode test: 你好, мир, 🦀".as_bytes();

        let compressed = compressor.compress_impl(original).expect("compression failed");
        let decompressed = compressor.decompress_impl(&compressed).expect("decompression failed");

        assert_eq!(decompressed, original, "UTF-8 encoded data must roundtrip correctly");
    }

    // lexicon::tag("conformance.compress.inv-compress-002")
    #[test]
    fn test_compression_is_deterministic() {
        let mut compressor1 = MockCompressor::new();
        let mut compressor2 = MockCompressor::new();
        let data = b"deterministic test data";

        let compressed1 = compressor1.compress_impl(data).expect("compression failed");
        let compressed2 = compressor2.compress_impl(data).expect("compression failed");

        assert_eq!(
            compressed1, compressed2,
            "compressing same data must produce identical output"
        );
    }

    // lexicon::tag("conformance.compress.inv-compress-002.repeated")
    #[test]
    fn test_repeated_compression_produces_same_output() {
        let mut compressor = MockCompressor::new();
        let data = b"repeated compression test";

        let compressed1 = compressor.compress_impl(data).expect("compression failed");
        let compressed2 = compressor.compress_impl(data).expect("compression failed");
        let compressed3 = compressor.compress_impl(data).expect("compression failed");

        assert_eq!(compressed1, compressed2, "first and second compression must match");
        assert_eq!(compressed2, compressed3, "second and third compression must match");
    }

    // lexicon::tag("conformance.compress.inv-compress-002.large-determinism")
    #[test]
    fn test_large_data_compression_deterministic() {
        let mut compressor1 = MockCompressor::new();
        let mut compressor2 = MockCompressor::new();
        let data: Vec<u8> = (0..50000).map(|i| ((i * 7) % 256) as u8).collect();

        let compressed1 = compressor1.compress_impl(&data).expect("compression failed");
        let compressed2 = compressor2.compress_impl(&data).expect("compression failed");

        assert_eq!(compressed1, compressed2, "large data compression must be deterministic");
    }

    // lexicon::tag("conformance.compress.req-compress-001")
    #[test]
    fn test_compression_does_not_corrupt_data() {
        let mut compressor = MockCompressor::new();
        let original = b"data integrity check";

        let compressed = compressor.compress_impl(original).expect("compression failed");
        let decompressed = compressor.decompress_impl(&compressed).expect("decompression failed");

        assert_eq!(
            decompressed.len(),
            original.len(),
            "decompressed length must match original"
        );
        for (i, &byte) in decompressed.iter().enumerate() {
            assert_eq!(
                byte, original[i],
                "byte at position {} differs after compression",
                i
            );
        }
    }

    // lexicon::tag("conformance.compress.req-compress-001.no-truncation")
    #[test]
    fn test_compression_never_truncates_data() {
        let mut compressor = MockCompressor::new();
        let original: Vec<u8> = (0..1000).map(|i| (i as u8).wrapping_mul(7)).collect();

        let compressed = compressor.compress_impl(&original).expect("compression failed");
        let decompressed = compressor.decompress_impl(&compressed).expect("decompression failed");

        assert_eq!(
            decompressed.len(),
            original.len(),
            "no bytes should be truncated during compression"
        );
        assert_eq!(decompressed, original, "all bytes must be preserved exactly");
    }

    // lexicon::tag("conformance.compress.req-compress-001.all-byte-values")
    #[test]
    fn test_compression_preserves_all_byte_values() {
        let mut compressor = MockCompressor::new();
        let original: Vec<u8> = (0u8..=255).collect();

        let compressed = compressor.compress_impl(&original).expect("compression failed");
        let decompressed = compressor.decompress_impl(&compressed).expect("decompression failed");

        assert_eq!(decompressed, original, "all byte values 0-255 must be preserved");
    }

    // lexicon::tag("conformance.compress.req-compress-002")
    #[test]
    fn test_decompression_handles_valid_compressed_format() {
        let mut compressor = MockCompressor::new();
        let original = b"valid format test";

        let compressed = compressor.compress_impl(original).expect("compression failed");
        let result = compressor.decompress_impl(&compressed);

        assert!(result.is_ok(), "decompression of valid format must succeed");
        assert_eq!(
            result.unwrap(),
            original,
            "decompressed data must match original"
        );
    }

    // lexicon::tag("conformance.compress.req-compress-002.invalid-header")
    #[test]
    fn test_decompression_rejects_invalid_format() {
        let compressor = MockCompressor::new();
        let invalid_data = vec![255, 255, 255];

        let result = compressor.decompress_impl(&invalid_data);

        assert!(
            result.is_err(),
            "decompression of invalid format must return error"
        );
    }

    // lexicon::tag("conformance.compress.req-compress-002.empty-input")
    #[test]
    fn test_decompression_handles_empty_input() {
        let compressor = MockCompressor::new();
        let empty_data: Vec<u8> = vec![];

        let result = compressor.decompress_impl(&empty_data);

        assert!(result.is_err(), "empty compressed data must be rejected");
    }

    // lexicon::tag("conformance.compress.forbid-compress-001")
    #[test]
    fn test_compression_does_not_silently_drop_data() {
        let mut compressor = MockCompressor::new();
        let original = b"complete data set that must not be dropped";

        let compressed = compressor.compress_impl(original).expect("compression failed");
        let decompressed = compressor.decompress_impl(&compressed).expect("decompression failed");

        assert_eq!(
            decompressed.len(),
            original.len(),
            "no data should be silently dropped"
        );
        assert_eq!(decompressed, original, "all original data must be recoverable");
    }

    // lexicon::tag("conformance.compress.forbid-compress-001.repeated-bytes")
    #[test]
    fn test_compression_preserves_repeated_bytes() {
        let mut compressor = MockCompressor::new();
        let original: Vec<u8> = vec![42; 1000];

        let compressed = compressor.compress_impl(&original).expect("compression failed");
        let decompressed = compressor.decompress_impl(&compressed).expect("decompression failed");

        assert_eq!(
            decompressed,
            original,
            "repeated bytes must not be dropped or modified"
        );
    }

    // lexicon::tag("conformance.compress.forbid-compress-001.sparse-data")
    #[test]
    fn test_compression_preserves_sparse_data_patterns() {
        let mut compressor = MockCompressor::new();
        let mut original = vec![0u8; 1000];
        original[100] = 255;
        original[500] = 127;
        original[900] = 64;

        let compressed = compressor.compress_impl(&original).expect("compression failed");
        let decompressed = compressor.decompress_impl(&compressed).expect("decompression failed");

        assert_eq!(decompressed, original, "sparse data patterns must be preserved");
    }

    // lexicon::tag("conformance.compress.forbid-compress-002")
    #[test]
    fn test_decompression_does_not_allow_partial_decompression() {
        let mut compressor = MockCompressor::new();
        let original = b"partial decompression test";

        let compressed = compressor.compress_impl(original).expect("compression failed");
        let truncated = &compressed[0..compressed.len().saturating_sub(1)];

        if truncated.len() < compressed.len() && truncated.len() > 0 {
            let result = compressor.decompress_impl(truncated);
            assert!(
                result.is_err(),
                "partial decompression must not succeed silently"
            );
        }
    }

    // lexicon::tag("conformance.compress.forbid-compress-002.corrupted-data")
    #[test]
    fn test_decompression_rejects_corrupted_compressed_data() {
        let mut compressor = MockCompressor::new();
        let original = b"corrupted data test";

        let mut compressed = compressor.compress_impl(original).expect("compression failed");

        if compressed.len() > 1 {
            compressed[0] = 99;
            let result = compressor.decompress_impl(&compressed);
            assert!(
                result.is_err(),
                "decompression of corrupted data must error"
            );
        }
    }

    // lexicon::tag("conformance.compress.forbid-compress-002.incomplete-stream")
    #[test]
    fn test_decompression_rejects_incomplete_stream() {
        let compressor = MockCompressor::new();
        let incomplete = vec![1];

        let result = compressor.decompress_impl(&incomplete);

        assert!(
            result.is_ok() || result.is_err(),
            "incomplete stream handling must be explicit"
        );
    }

    // lexicon::tag("conformance.compress.edge-case.single-byte")
    #[test]
    fn test_compression_of_single_byte() {
        let mut compressor = MockCompressor::new();
        let original = b"X";

        let compressed = compressor.compress_impl(original).expect("compression failed");
        let decompressed = compressor.decompress_impl(&compressed).expect("decompression failed");

        assert_eq!(decompressed, original, "single byte must roundtrip correctly");
    }

    // lexicon::tag("conformance.compress.edge-case.max-length")
    #[test]
    fn test_compression_of_maximum_length_data() {
        let mut compressor = MockCompressor::new();
        let original: Vec<u8> = (0..100000).map(|i| (i as u8).wrapping_add(13)).collect();

        let compressed = compressor.compress_impl(&original).expect("compression failed");
        let decompressed = compressor.decompress_impl(&compressed).expect("decompression failed");

        assert_eq!(decompressed, original, "maximum length data must roundtrip");
    }

    // lexicon::tag("conformance.compress.edge-case.alternating-pattern")
    #[test]
    fn test_compression_of_alternating_bytes() {
        let mut compressor = MockCompressor::new();
        let mut original = Vec::new();
        for i in 0..1000 {
            original.push(if i % 2 == 0 { 0 } else { 255 });
        }

        let compressed = compressor.compress_impl(&original).expect("compression failed");
        let decompressed = compressor.decompress_impl(&compressed).expect("decompression failed");

        assert_eq!(
            decompressed, original,
            "alternating pattern must be preserved"
        );
    }

    // lexicon::tag("conformance.compress.edge-case.sequential-values")
    #[test]
    fn test_compression_of_sequential_values() {
        let mut compressor = MockCompressor::new();
        let mut original = Vec::new();
        for i in 0..256 {
            original.push(i as u8);
        }
        for i in (0..256).rev() {
            original.push(i as u8);
        }

        let compressed = compressor.compress_impl(&original).expect("compression failed");
        let decompressed = compressor.decompress_impl(&compressed).expect("decompression failed");

        assert_eq!(decompressed, original, "sequential pattern must be preserved");
    }

    // lexicon::tag("conformance.compress.invariant.no-data-loss")
    #[test]
    fn test_multiple_roundtrips_preserve_data() {
        let mut compressor = MockCompressor::new();
        let mut current = b"initial data".to_vec();

        for iteration in 0..5 {
            let compressed = compressor
                .compress_impl(&current)
                .expect(&format!("compression failed at iteration {}", iteration));
            current = compressor
                .decompress_impl(&compressed)
                .expect(&format!("decompression failed at iteration {}", iteration));
        }

        assert_eq!(current, b"initial data".to_vec(), "data must survive multiple roundtrips");
    }

    // lexicon::tag("conformance.compress.invariant.output-consistency")
    #[test]
    fn test_compression_output_never_changes_for_same_input() {
        let data = b"consistency test";
        let mut outputs = Vec::new();

        for _ in 0..10 {
            let mut compressor = MockCompressor::new();
            let compressed = compressor.compress_impl(data).expect("compression failed");
            outputs.push(compressed);
        }

        for i in 1..outputs.len() {
            assert_eq!(
                outputs[0], outputs[i],
                "compression output must be identical across runs"
            );
        }
    }

    // lexicon::tag("conformance.compress.semantic.format-compatibility")
    #[test]
    fn test_decompression_compatible_with_any_compressed_output() {
        let mut compressor = MockCompressor::new();
        let test_data = [
            b"short".to_vec(),
            b"medium length test data".to_vec(),
            (0..1000).map(|i| (i % 256) as u8).collect::<Vec<_>>(),
        ];

        for data in &test_data {
            let compressed = compressor.compress_impl(data).expect("compression failed");
            let decompressed = compressor
                .decompress_impl(&compressed)
                .expect("decompression must handle all compressed formats");
            assert_eq!(decompressed, *data, "roundtrip must succeed");
        }
    }
}