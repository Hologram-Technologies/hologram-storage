use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::StorageError;
use crate::storage::backend::{Backend, InMemoryBackend};

/// blake3 content hash.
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

/// Compute the blake3 content hash of `content`. Pure; independent of any store.
pub fn hash_content(content: &[u8]) -> ContentHash {
    ContentHash(*blake3::hash(content).as_bytes())
}

/// Content-addressing system over a pluggable byte [`Backend`].
///
/// Stores content keyed by its blake3 hash. Storing the same content twice is
/// idempotent and returns the same hash. Defaults to an in-memory backend; pass
/// any [`Backend`] via [`ContentAddressingSystem::with_backend`] to make the
/// snapshot bytes durable or otherwise custom-stored.
#[derive(Debug)]
pub struct ContentAddressingSystem<B: Backend = InMemoryBackend> {
    backend: B,
}

impl Default for ContentAddressingSystem<InMemoryBackend> {
    fn default() -> Self {
        Self::new()
    }
}

impl ContentAddressingSystem<InMemoryBackend> {
    /// Create an in-memory content-addressing system.
    pub fn new() -> Self {
        Self {
            backend: InMemoryBackend::new(),
        }
    }
}

impl<B: Backend> ContentAddressingSystem<B>
where
    B::Error: Into<StorageError>,
{
    /// Create a content-addressing system over an explicit backend.
    pub fn with_backend(backend: B) -> Self {
        Self { backend }
    }

    /// Store content and return its hash. Idempotent for identical content.
    pub fn store(&mut self, content: Vec<u8>) -> Result<ContentHash, StorageError> {
        let hash = hash_content(&content);
        self.backend
            .put(hash.as_bytes(), &content)
            .map_err(Into::into)?;
        Ok(hash)
    }

    /// Retrieve content by hash.
    pub fn retrieve(&self, hash: &ContentHash) -> Result<Option<Vec<u8>>, StorageError> {
        self.backend.get(hash.as_bytes()).map_err(Into::into)
    }

    /// Check if content exists for the given hash.
    pub fn contains(&self, hash: &ContentHash) -> Result<bool, StorageError> {
        self.backend.exists(hash.as_bytes()).map_err(Into::into)
    }

    /// Delete content by hash. Returns `true` if it existed.
    pub fn delete(&mut self, hash: &ContentHash) -> Result<bool, StorageError> {
        self.backend.delete(hash.as_bytes()).map_err(Into::into)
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
        let h1 = hash_content(&content);
        let h2 = hash_content(&content);
        assert_eq!(h1, h2);
    }

    #[test]
    fn different_content_different_hash() {
        let h1 = hash_content(b"content one");
        let h2 = hash_content(b"content two");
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
        let h1 = hash_content(&content);
        let h2 = hash_content(&content);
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
        let hash = hash_content(b"not stored");
        assert_eq!(cas.retrieve(&hash).unwrap(), None);
    }

    #[test]
    fn generic_over_an_injected_backend_hs_18() {
        use crate::storage::backend::InMemoryBackend;
        // Construct over an explicit backend (not the default constructor).
        let mut cas = ContentAddressingSystem::with_backend(InMemoryBackend::new());
        let hash = cas.store(b"pluggable backend".to_vec()).unwrap();
        assert_eq!(
            cas.retrieve(&hash).unwrap(),
            Some(b"pluggable backend".to_vec())
        );
        assert!(cas.contains(&hash).unwrap());
        // The free hash_content agrees with what store produced.
        assert_eq!(hash, hash_content(b"pluggable backend"));
        assert!(cas.delete(&hash).unwrap());
        assert!(!cas.contains(&hash).unwrap());
    }
}
