//! Conformance test suite for serialization-strategy
//!
//! Tests that implementations satisfy the contract invariants.

use std::collections::HashMap;

/// Trait that implementations must satisfy for conformance testing.
pub trait SerializationStrategyConformance {
    type Instance;
    type Data: Clone + PartialEq + std::fmt::Debug;
    type Error: std::fmt::Debug;
    
    fn create_instance() -> Self::Instance;
    fn create_test_data() -> Vec<Self::Data>;
    fn serialize(instance: &Self::Instance, data: &Self::Data) -> Result<Vec<u8>, Self::Error>;
    fn deserialize(instance: &Self::Instance, bytes: &[u8]) -> Result<Self::Data, Self::Error>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_conformance_test<T: SerializationStrategyConformance>() {
        test_roundtrip_invariant::<T>();
        test_deterministic_serialization::<T>();
        test_empty_data_handling::<T>();
        test_large_data_handling::<T>();
        test_malformed_data_handling::<T>();
        test_zero_length_input::<T>();
        test_consistency_across_instances::<T>();
        test_serialization_stability::<T>();
    }

    // lexicon::tag("conformance.roundtrip")
    #[test]
    fn test_roundtrip_invariant<T: SerializationStrategyConformance>() {
        let instance = T::create_instance();
        let test_data = T::create_test_data();

        for data in test_data {
            let serialized = T::serialize(&instance, &data)
                .expect("Serialization should succeed for valid data");
            
            let deserialized = T::deserialize(&instance, &serialized)
                .expect("Deserialization should succeed for valid serialized data");
            
            assert_eq!(data, deserialized, "Roundtrip invariant violated");
        }
    }

    // lexicon::tag("conformance.deterministic")
    #[test]
    fn test_deterministic_serialization<T: SerializationStrategyConformance>() {
        let instance = T::create_instance();
        let test_data = T::create_test_data();

        for data in test_data {
            let serialized1 = T::serialize(&instance, &data)
                .expect("First serialization should succeed");
            let serialized2 = T::serialize(&instance, &data)
                .expect("Second serialization should succeed");
            
            assert_eq!(serialized1, serialized2, 
                "Serialization must be deterministic for identical data");
        }
    }

    // lexicon::tag("conformance.empty_data")
    #[test]
    fn test_empty_data_handling<T: SerializationStrategyConformance>() {
        let instance = T::create_instance();
        let empty_bytes = Vec::<u8>::new();
        
        let result = T::deserialize(&instance, &empty_bytes);
        
        match result {
            Ok(_) => {
                // If empty data is valid, ensure it roundtrips
                let data = result.unwrap();
                let re_serialized = T::serialize(&instance, &data)
                    .expect("Re-serialization should succeed");
                let re_deserialized = T::deserialize(&instance, &re_serialized)
                    .expect("Re-deserialization should succeed");
                assert_eq!(data, re_deserialized);
            }
            Err(_) => {
                // Empty data rejection is acceptable behavior
            }
        }
    }

    // lexicon::tag("conformance.large_data")
    #[test]
    fn test_large_data_handling<T: SerializationStrategyConformance>() {
        let instance = T::create_instance();
        let test_data = T::create_test_data();
        
        if let Some(data) = test_data.first() {
            // Test with the largest reasonable data from test set
            let serialized = T::serialize(&instance, data);
            
            match serialized {
                Ok(bytes) => {
                    assert!(!bytes.is_empty(), "Serialized data should not be empty");
                    
                    let deserialized = T::deserialize(&instance, &bytes)
                        .expect("Large data deserialization should succeed");
                    assert_eq!(*data, deserialized);
                }
                Err(_) => {
                    // Large data rejection is acceptable if consistent
                }
            }
        }
    }

    // lexicon::tag("conformance.malformed_data")
    #[test]
    fn test_malformed_data_handling<T: SerializationStrategyConformance>() {
        let instance = T::create_instance();
        
        let malformed_inputs = vec![
            vec![0xFF, 0xFF, 0xFF, 0xFF], // Invalid bytes
            vec![0x00, 0x01, 0x02], // Truncated data
            vec![0xDE, 0xAD, 0xBE, 0xEF], // Random bytes
        ];
        
        for malformed in malformed_inputs {
            let result = T::deserialize(&instance, &malformed);
            
            match result {
                Ok(_) => {
                    // If malformed data is accepted, it should still roundtrip
                    let data = result.unwrap();
                    let re_serialized = T::serialize(&instance, &data)
                        .expect("Re-serialization should succeed");
                    let re_deserialized = T::deserialize(&instance, &re_serialized)
                        .expect("Re-deserialization should succeed");
                    assert_eq!(data, re_deserialized);
                }
                Err(_) => {
                    // Malformed data rejection is expected behavior
                }
            }
        }
    }

    // lexicon::tag("conformance.zero_length")
    #[test]
    fn test_zero_length_input<T: SerializationStrategyConformance>() {
        let instance = T::create_instance();
        let zero_bytes = vec![0u8; 0];
        
        // Zero-length input handling should be consistent
        let result = T::deserialize(&instance, &zero_bytes);
        
        // Either accept and roundtrip, or reject consistently
        if let Ok(data) = result {
            let serialized = T::serialize(&instance, &data)
                .expect("Serialization of zero-length result should succeed");
            let deserialized = T::deserialize(&instance, &serialized)
                .expect("Deserialization should succeed");
            assert_eq!(data, deserialized);
        }
    }

    // lexicon::tag("conformance.instance_consistency")
    #[test]
    fn test_consistency_across_instances<T: SerializationStrategyConformance>() {
        let instance1 = T::create_instance();
        let instance2 = T::create_instance();
        let test_data = T::create_test_data();

        for data in test_data {
            let serialized1 = T::serialize(&instance1, &data);
            let serialized2 = T::serialize(&instance2, &data);
            
            if let (Ok(bytes1), Ok(bytes2)) = (serialized1, serialized2) {
                assert_eq!(bytes1, bytes2, 
                    "Different instances should produce identical serialization");
                
                // Cross-instance deserialization should work
                let deserialized1 = T::deserialize(&instance2, &bytes1)
                    .expect("Cross-instance deserialization should succeed");
                let deserialized2 = T::deserialize(&instance1, &bytes2)
                    .expect("Cross-instance deserialization should succeed");
                
                assert_eq!(data, deserialized1);
                assert_eq!(data, deserialized2);
            }
        }
    }

    // lexicon::tag("conformance.serialization_stability")
    #[test]
    fn test_serialization_stability<T: SerializationStrategyConformance>() {
        let instance = T::create_instance();
        let test_data = T::create_test_data();
        let mut serialization_map = HashMap::new();

        // First pass: record serializations
        for (index, data) in test_data.iter().enumerate() {
            if let Ok(serialized) = T::serialize(&instance, data) {
                serialization_map.insert(index, serialized);
            }
        }

        // Second pass: verify stability
        for (index, data) in test_data.iter().enumerate() {
            if let Some(expected_bytes) = serialization_map.get(&index) {
                let current_serialized = T::serialize(&instance, data)
                    .expect("Serialization should be stable");
                
                assert_eq!(*expected_bytes, current_serialized,
                    "Serialization output must be stable across calls");
            }
        }
    }

    // lexicon::tag("conformance.size_bounds")
    #[test]
    fn test_serialization_size_bounds<T: SerializationStrategyConformance>() {
        let instance = T::create_instance();
        let test_data = T::create_test_data();

        for data in test_data {
            if let Ok(serialized) = T::serialize(&instance, &data) {
                // Serialized data should have reasonable size bounds
                assert!(serialized.len() <= 1_000_000, 
                    "Serialized data should not exceed reasonable size limits");
                
                // Non-empty serialization for non-trivial data
                if serialized.is_empty() {
                    // Only accept empty serialization if it roundtrips correctly
                    let deserialized = T::deserialize(&instance, &serialized)
                        .expect("Empty serialization should deserialize");
                    assert_eq!(data, deserialized);
                }
            }
        }
    }

    // lexicon::tag("conformance.error_consistency")
    #[test]
    fn test_error_consistency<T: SerializationStrategyConformance>() {
        let instance = T::create_instance();
        let invalid_bytes = vec![0xBA, 0xD0, 0xDA, 0x7A];
        
        // Multiple attempts to deserialize the same invalid data should produce consistent errors
        let result1 = T::deserialize(&instance, &invalid_bytes);
        let result2 = T::deserialize(&instance, &invalid_bytes);
        
        match (result1, result2) {
            (Ok(data1), Ok(data2)) => {
                assert_eq!(data1, data2, "Successful deserializations should be identical");
            }
            (Err(_), Err(_)) => {
                // Both failed - error consistency is acceptable
            }
            _ => {
                panic!("Inconsistent error behavior - one call succeeded, one failed");
            }
        }
    }
}