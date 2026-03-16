use crate::error::StorageError;

/// Trait for serialization strategies.
pub trait SerializationStrategy {
    fn serialize(&self, data: &[u8]) -> Result<Vec<u8>, StorageError>;
    fn deserialize(&self, bytes: &[u8]) -> Result<Vec<u8>, StorageError>;
}

/// rkyv-based serialization strategy for raw byte data.
///
/// Serializes `Vec<u8>` using rkyv's zero-copy format. The serialized
/// output includes length metadata for zero-copy deserialization.
#[derive(Debug, Default)]
pub struct RkyvStrategy;

impl RkyvStrategy {
    pub fn new() -> Self {
        Self
    }
}

impl SerializationStrategy for RkyvStrategy {
    fn serialize(&self, data: &[u8]) -> Result<Vec<u8>, StorageError> {
        let vec_data = data.to_vec();
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&vec_data).map_err(|e| {
            StorageError::SerializationFailed {
                detail: e.to_string(),
            }
        })?;
        Ok(bytes.to_vec())
    }

    fn deserialize(&self, bytes: &[u8]) -> Result<Vec<u8>, StorageError> {
        let archived = rkyv::access::<rkyv::Archived<Vec<u8>>, rkyv::rancor::Error>(bytes)
            .map_err(|e| StorageError::DeserializationFailed {
                detail: e.to_string(),
            })?;
        let deserialized: Vec<u8> = rkyv::deserialize::<Vec<u8>, rkyv::rancor::Error>(archived)
            .map_err(|e| StorageError::DeserializationFailed {
                detail: e.to_string(),
            })?;
        Ok(deserialized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let strategy = RkyvStrategy::new();
        let data = b"hello world";
        let serialized = strategy.serialize(data).unwrap();
        let deserialized = strategy.deserialize(&serialized).unwrap();
        assert_eq!(deserialized, data);
    }

    #[test]
    fn deterministic() {
        let strategy = RkyvStrategy::new();
        let data = b"deterministic";
        let s1 = strategy.serialize(data).unwrap();
        let s2 = strategy.serialize(data).unwrap();
        assert_eq!(s1, s2);
    }

    #[test]
    fn empty_data() {
        let strategy = RkyvStrategy::new();
        let serialized = strategy.serialize(b"").unwrap();
        let deserialized = strategy.deserialize(&serialized).unwrap();
        assert!(deserialized.is_empty());
    }

    #[test]
    fn large_data() {
        let strategy = RkyvStrategy::new();
        let data: Vec<u8> = (0..100_000).map(|i| (i % 256) as u8).collect();
        let serialized = strategy.serialize(&data).unwrap();
        assert!(serialized.len() <= 1_000_000);
        let deserialized = strategy.deserialize(&serialized).unwrap();
        assert_eq!(deserialized, data);
    }

    #[test]
    fn malformed_data_returns_error() {
        let strategy = RkyvStrategy::new();
        let invalid = vec![0xFF, 0xFF, 0xFF, 0xFF];
        assert!(strategy.deserialize(&invalid).is_err());
    }

    #[test]
    fn consistency_across_instances() {
        let s1 = RkyvStrategy::new();
        let s2 = RkyvStrategy::new();
        let data = b"cross-instance";
        let bytes1 = s1.serialize(data).unwrap();
        let bytes2 = s2.serialize(data).unwrap();
        assert_eq!(bytes1, bytes2);

        let d1 = s2.deserialize(&bytes1).unwrap();
        let d2 = s1.deserialize(&bytes2).unwrap();
        assert_eq!(d1, data);
        assert_eq!(d2, data);
    }

    #[test]
    fn binary_data() {
        let strategy = RkyvStrategy::new();
        let data: Vec<u8> = (0..=255u8).collect();
        let serialized = strategy.serialize(&data).unwrap();
        let deserialized = strategy.deserialize(&serialized).unwrap();
        assert_eq!(deserialized, data);
    }

    #[test]
    fn error_consistency() {
        let strategy = RkyvStrategy::new();
        let invalid = vec![0xBA, 0xD0, 0xDA, 0x7A];
        let r1 = strategy.deserialize(&invalid);
        let r2 = strategy.deserialize(&invalid);
        assert!(r1.is_err());
        assert!(r2.is_err());
    }
}
