use std::collections::HashMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::StorageError;

/// SHA-256 content hash.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContentHash([u8; 32]);

impl fmt::Debug for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ContentHash(")?;
        for byte in &self.0 {
            write!(f, "{byte:02x}")?;
        }
        write!(f, ")")
    }
}

impl ContentHash {
    /// Returns the raw 32-byte hash.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Reconstruct a ContentHash from a byte slice.
    /// Panics if the slice is not exactly 32 bytes.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut arr = [0u8; 32];
        arr.copy_from_slice(bytes);
        Self(arr)
    }
}

/// Content-addressing system using SHA-256.
///
/// Stores content keyed by its hash. Storing the same content
/// twice is idempotent and returns the same hash.
#[derive(Debug)]
pub struct ContentAddressingSystem {
    storage: HashMap<ContentHash, Vec<u8>>,
}

impl Default for ContentAddressingSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl ContentAddressingSystem {
    pub fn new() -> Self {
        Self {
            storage: HashMap::new(),
        }
    }

    /// Compute the SHA-256 hash of the given content.
    pub fn hash_content(content: &[u8]) -> ContentHash {
        let mut hasher = Sha256::new();
        hasher.update(content);
        let result = hasher.finalize();
        ContentHash(result.into())
    }

    /// Store content and return its hash. Idempotent for identical content.
    pub fn store(&mut self, content: Vec<u8>) -> Result<ContentHash, StorageError> {
        let hash = Self::hash_content(&content);
        self.storage.insert(hash.clone(), content);
        Ok(hash)
    }

    /// Retrieve content by hash.
    pub fn retrieve(&self, hash: &ContentHash) -> Result<Option<Vec<u8>>, StorageError> {
        Ok(self.storage.get(hash).cloned())
    }

    /// Check if content exists for the given hash.
    pub fn contains(&self, hash: &ContentHash) -> Result<bool, StorageError> {
        Ok(self.storage.contains_key(hash))
    }

    /// Delete content by hash. Returns `true` if it existed.
    pub fn delete(&mut self, hash: &ContentHash) -> Result<bool, StorageError> {
        Ok(self.storage.remove(hash).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_and_retrieve() {
        let mut cas = ContentAddressingSystem::new();
        let content = b"hello world".to_vec();
        let hash = cas.store(content.clone()).unwrap();
        assert_eq!(cas.retrieve(&hash).unwrap(), Some(content));
    }

    #[test]
    fn hash_determinism() {
        let content = b"deterministic test".to_vec();
        let h1 = ContentAddressingSystem::hash_content(&content);
        let h2 = ContentAddressingSystem::hash_content(&content);
        assert_eq!(h1, h2);
    }

    #[test]
    fn different_content_different_hash() {
        let h1 = ContentAddressingSystem::hash_content(b"content one");
        let h2 = ContentAddressingSystem::hash_content(b"content two");
        assert_ne!(h1, h2);
    }

    #[test]
    fn idempotent_storage() {
        let mut cas = ContentAddressingSystem::new();
        let content = b"same content".to_vec();
        let h1 = cas.store(content.clone()).unwrap();
        let h2 = cas.store(content).unwrap();
        assert_eq!(h1, h2);
    }

    #[test]
    fn contains_consistency() {
        let mut cas = ContentAddressingSystem::new();
        let content = b"test".to_vec();
        let hash = cas.store(content).unwrap();
        assert!(cas.contains(&hash).unwrap());
        cas.delete(&hash).unwrap();
        assert!(!cas.contains(&hash).unwrap());
    }

    #[test]
    fn deletion_behavior() {
        let mut cas = ContentAddressingSystem::new();
        let hash = cas.store(b"delete me".to_vec()).unwrap();
        assert!(cas.delete(&hash).unwrap());
        assert!(!cas.delete(&hash).unwrap());
        assert_eq!(cas.retrieve(&hash).unwrap(), None);
    }

    #[test]
    fn empty_content() {
        let mut cas = ContentAddressingSystem::new();
        let hash = cas.store(vec![]).unwrap();
        assert_eq!(cas.retrieve(&hash).unwrap(), Some(vec![]));
    }

    #[test]
    fn large_content() {
        let mut cas = ContentAddressingSystem::new();
        let data: Vec<u8> = (0..1_000_000).map(|i| (i % 256) as u8).collect();
        let hash = cas.store(data.clone()).unwrap();
        assert_eq!(cas.retrieve(&hash).unwrap(), Some(data));
    }

    #[test]
    fn hash_stability_across_instances() {
        let content = b"stable hash test".to_vec();
        let h1 = ContentAddressingSystem::hash_content(&content);
        let h2 = ContentAddressingSystem::hash_content(&content);
        assert_eq!(h1, h2);
    }

    #[test]
    fn binary_content() {
        let mut cas = ContentAddressingSystem::new();
        let data = vec![0x00, 0xFF, 0xDE, 0xAD, 0xBE, 0xEF];
        let hash = cas.store(data.clone()).unwrap();
        assert_eq!(cas.retrieve(&hash).unwrap(), Some(data));
    }

    #[test]
    fn retrieve_nonexistent() {
        let cas = ContentAddressingSystem::new();
        let hash = ContentAddressingSystem::hash_content(b"not stored");
        assert_eq!(cas.retrieve(&hash).unwrap(), None);
    }
}
