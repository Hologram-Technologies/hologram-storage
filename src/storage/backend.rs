use std::collections::HashMap;
#[cfg(feature = "async")]
use std::sync::Arc;

use crate::error::StorageError;

/// Low-level byte-oriented storage backend.
///
/// Implementations must be thread-safe (`Send + Sync`).
pub trait Backend: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;

    fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Self::Error>;
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), Self::Error>;
    fn delete(&mut self, key: &[u8]) -> Result<bool, Self::Error>;
    fn exists(&self, key: &[u8]) -> Result<bool, Self::Error>;
    fn list_keys(&self) -> Result<Vec<Vec<u8>>, Self::Error>;
    fn clear(&mut self) -> Result<(), Self::Error>;
    fn size(&self) -> Result<u64, Self::Error>;
}

/// In-memory backend backed by a `HashMap`.
#[derive(Debug, Default)]
pub struct InMemoryBackend {
    data: HashMap<Vec<u8>, Vec<u8>>,
}

impl InMemoryBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Backend for InMemoryBackend {
    type Error = StorageError;

    fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Self::Error> {
        Ok(self.data.get(key).cloned())
    }

    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), Self::Error> {
        self.data.insert(key.to_vec(), value.to_vec());
        Ok(())
    }

    fn delete(&mut self, key: &[u8]) -> Result<bool, Self::Error> {
        Ok(self.data.remove(key).is_some())
    }

    fn exists(&self, key: &[u8]) -> Result<bool, Self::Error> {
        Ok(self.data.contains_key(key))
    }

    fn list_keys(&self) -> Result<Vec<Vec<u8>>, Self::Error> {
        Ok(self.data.keys().cloned().collect())
    }

    fn clear(&mut self) -> Result<(), Self::Error> {
        self.data.clear();
        Ok(())
    }

    fn size(&self) -> Result<u64, Self::Error> {
        Ok(self.data.len() as u64)
    }
}

/// Async variant of [`Backend`] for use in tokio async contexts.
///
/// Uses `&self` (not `&mut self`) to allow `Arc`-shared access across tasks.
/// Implementations must provide interior mutability (e.g. `tokio::sync::Mutex`).
///
/// Enabled by the `async` feature flag.
#[cfg(feature = "async")]
#[async_trait::async_trait]
pub trait AsyncBackend: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Self::Error>;
    async fn put(&self, key: &[u8], value: &[u8]) -> Result<(), Self::Error>;
    async fn delete(&self, key: &[u8]) -> Result<bool, Self::Error>;
    async fn exists(&self, key: &[u8]) -> Result<bool, Self::Error>;
    async fn list_keys(&self) -> Result<Vec<Vec<u8>>, Self::Error>;
    async fn size(&self) -> Result<u64, Self::Error>;
}

/// Adapts any synchronous [`Backend`] for use as an [`AsyncBackend`].
///
/// Wraps the backend in `Arc<tokio::sync::Mutex<B>>` to provide shared,
/// concurrent async access. Each call acquires the lock, delegates to the
/// synchronous backend, then releases it.
///
/// Enabled by the `async` feature flag.
#[cfg(feature = "async")]
pub struct SyncBackendAdapter<B: Backend> {
    inner: Arc<tokio::sync::Mutex<B>>,
}

#[cfg(feature = "async")]
impl<B: Backend> SyncBackendAdapter<B> {
    pub fn new(backend: B) -> Self {
        Self {
            inner: Arc::new(tokio::sync::Mutex::new(backend)),
        }
    }
}

#[cfg(feature = "async")]
#[async_trait::async_trait]
impl<B: Backend + 'static> AsyncBackend for SyncBackendAdapter<B>
where
    B::Error: Into<StorageError>,
{
    type Error = StorageError;

    async fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, StorageError> {
        self.inner.lock().await.get(key).map_err(Into::into)
    }

    async fn put(&self, key: &[u8], value: &[u8]) -> Result<(), StorageError> {
        self.inner.lock().await.put(key, value).map_err(Into::into)
    }

    async fn delete(&self, key: &[u8]) -> Result<bool, StorageError> {
        self.inner.lock().await.delete(key).map_err(Into::into)
    }

    async fn exists(&self, key: &[u8]) -> Result<bool, StorageError> {
        self.inner.lock().await.exists(key).map_err(Into::into)
    }

    async fn list_keys(&self) -> Result<Vec<Vec<u8>>, StorageError> {
        self.inner.lock().await.list_keys().map_err(Into::into)
    }

    async fn size(&self) -> Result<u64, StorageError> {
        self.inner.lock().await.size().map_err(Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_nonexistent_returns_none() {
        let backend = InMemoryBackend::new();
        assert_eq!(backend.get(b"missing").unwrap(), None);
    }

    #[test]
    fn put_get_roundtrip() {
        let mut backend = InMemoryBackend::new();
        backend.put(b"key", b"value").unwrap();
        assert_eq!(backend.get(b"key").unwrap(), Some(b"value".to_vec()));
    }

    #[test]
    fn put_overwrites() {
        let mut backend = InMemoryBackend::new();
        backend.put(b"key", b"v1").unwrap();
        backend.put(b"key", b"v2").unwrap();
        assert_eq!(backend.get(b"key").unwrap(), Some(b"v2".to_vec()));
    }

    #[test]
    fn delete_existing() {
        let mut backend = InMemoryBackend::new();
        backend.put(b"key", b"val").unwrap();
        assert!(backend.delete(b"key").unwrap());
        assert_eq!(backend.get(b"key").unwrap(), None);
    }

    #[test]
    fn delete_nonexistent() {
        let mut backend = InMemoryBackend::new();
        assert!(!backend.delete(b"missing").unwrap());
    }

    #[test]
    fn exists_checks() {
        let mut backend = InMemoryBackend::new();
        assert!(!backend.exists(b"key").unwrap());
        backend.put(b"key", b"val").unwrap();
        assert!(backend.exists(b"key").unwrap());
    }

    #[test]
    fn list_keys_and_size() {
        let mut backend = InMemoryBackend::new();
        assert!(backend.list_keys().unwrap().is_empty());
        assert_eq!(backend.size().unwrap(), 0);

        backend.put(b"k1", b"v1").unwrap();
        backend.put(b"k2", b"v2").unwrap();
        assert_eq!(backend.size().unwrap(), 2);
        assert_eq!(backend.list_keys().unwrap().len(), 2);
    }

    #[test]
    fn clear_removes_all() {
        let mut backend = InMemoryBackend::new();
        backend.put(b"k1", b"v1").unwrap();
        backend.put(b"k2", b"v2").unwrap();
        backend.clear().unwrap();
        assert_eq!(backend.size().unwrap(), 0);
        assert!(backend.list_keys().unwrap().is_empty());
    }

    #[test]
    fn empty_key_and_value() {
        let mut backend = InMemoryBackend::new();
        backend.put(b"", b"val").unwrap();
        assert_eq!(backend.get(b"").unwrap(), Some(b"val".to_vec()));

        backend.put(b"key", b"").unwrap();
        assert_eq!(backend.get(b"key").unwrap(), Some(b"".to_vec()));
    }

    #[test]
    fn binary_data_preserved() {
        let mut backend = InMemoryBackend::new();
        let key = &[0x00, 0xFF, 0x80, 0x7F];
        let value = &[0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0xFF];
        backend.put(key, value).unwrap();
        assert_eq!(backend.get(key).unwrap(), Some(value.to_vec()));
    }

    #[test]
    fn large_data() {
        let mut backend = InMemoryBackend::new();
        let large = vec![0u8; 1024 * 1024];
        backend.put(b"big", &large).unwrap();
        assert_eq!(backend.get(b"big").unwrap(), Some(large));
    }

    #[test]
    fn size_tracks_operations() {
        let mut backend = InMemoryBackend::new();
        assert_eq!(backend.size().unwrap(), 0);
        backend.put(b"k1", b"v").unwrap();
        assert_eq!(backend.size().unwrap(), 1);
        backend.put(b"k2", b"v").unwrap();
        assert_eq!(backend.size().unwrap(), 2);
        backend.delete(b"k1").unwrap();
        assert_eq!(backend.size().unwrap(), 1);
    }

    #[test]
    fn consistency_after_delete() {
        let mut backend = InMemoryBackend::new();
        backend.put(b"k", b"v").unwrap();
        backend.delete(b"k").unwrap();
        assert!(!backend.exists(b"k").unwrap());
        assert!(!backend.list_keys().unwrap().contains(&b"k".to_vec()));
        assert_eq!(backend.size().unwrap(), 0);
    }
}
