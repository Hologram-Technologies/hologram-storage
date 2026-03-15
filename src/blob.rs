use std::collections::HashMap;

use crate::error::StorageError;

/// Unique identifier for a stored blob.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlobId(u64);

impl BlobId {
    /// Returns the inner numeric identifier.
    pub fn as_u64(&self) -> u64 {
        self.0
    }
}

/// In-memory blob storage with auto-incrementing IDs.
#[derive(Debug)]
pub struct BlobStorage {
    blobs: HashMap<BlobId, Vec<u8>>,
    next_id: u64,
}

impl Default for BlobStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl BlobStorage {
    pub fn new() -> Self {
        Self {
            blobs: HashMap::new(),
            next_id: 1,
        }
    }

    pub fn store_blob(&mut self, data: Vec<u8>) -> Result<BlobId, StorageError> {
        let id = BlobId(self.next_id);
        self.next_id += 1;
        self.blobs.insert(id, data);
        Ok(id)
    }

    pub fn retrieve_blob(&self, id: &BlobId) -> Result<Option<Vec<u8>>, StorageError> {
        Ok(self.blobs.get(id).cloned())
    }

    pub fn delete_blob(&mut self, id: &BlobId) -> Result<bool, StorageError> {
        Ok(self.blobs.remove(id).is_some())
    }

    pub fn list_blobs(&self) -> Result<Vec<BlobId>, StorageError> {
        Ok(self.blobs.keys().copied().collect())
    }

    pub fn blob_exists(&self, id: &BlobId) -> Result<bool, StorageError> {
        Ok(self.blobs.contains_key(id))
    }

    pub fn blob_size(&self, id: &BlobId) -> Result<Option<usize>, StorageError> {
        Ok(self.blobs.get(id).map(|data| data.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_and_retrieve() {
        let mut store = BlobStorage::new();
        let data = b"Hello, World!".to_vec();
        let id = store.store_blob(data.clone()).unwrap();
        let retrieved = store.retrieve_blob(&id).unwrap().unwrap();
        assert_eq!(retrieved, data);
    }

    #[test]
    fn empty_blob() {
        let mut store = BlobStorage::new();
        let id = store.store_blob(vec![]).unwrap();
        let retrieved = store.retrieve_blob(&id).unwrap().unwrap();
        assert!(retrieved.is_empty());
        assert_eq!(store.blob_size(&id).unwrap(), Some(0));
    }

    #[test]
    fn large_blob() {
        let mut store = BlobStorage::new();
        let data: Vec<u8> = (0..1_000_000).map(|i| (i % 256) as u8).collect();
        let id = store.store_blob(data.clone()).unwrap();
        let retrieved = store.retrieve_blob(&id).unwrap().unwrap();
        assert_eq!(retrieved.len(), data.len());
        assert_eq!(retrieved, data);
        assert_eq!(store.blob_size(&id).unwrap(), Some(data.len()));
    }

    #[test]
    fn duplicate_blobs_get_different_ids() {
        let mut store = BlobStorage::new();
        let data = b"duplicate".to_vec();
        let id1 = store.store_blob(data.clone()).unwrap();
        let id2 = store.store_blob(data.clone()).unwrap();
        assert_ne!(id1, id2);
        assert_eq!(
            store.retrieve_blob(&id1).unwrap().unwrap(),
            store.retrieve_blob(&id2).unwrap().unwrap()
        );
    }

    #[test]
    fn delete_blob_operations() {
        let mut store = BlobStorage::new();
        let id = store.store_blob(b"delete me".to_vec()).unwrap();
        assert!(store.blob_exists(&id).unwrap());
        assert!(store.delete_blob(&id).unwrap());
        assert!(!store.blob_exists(&id).unwrap());
        assert!(!store.delete_blob(&id).unwrap());
        assert!(store.retrieve_blob(&id).unwrap().is_none());
        assert!(store.blob_size(&id).unwrap().is_none());
    }

    #[test]
    fn list_blobs_tracks_operations() {
        let mut store = BlobStorage::new();
        assert!(store.list_blobs().unwrap().is_empty());

        let mut ids = Vec::new();
        for i in 0..5 {
            let id = store.store_blob(format!("blob {i}").into_bytes()).unwrap();
            ids.push(id);
        }
        let list = store.list_blobs().unwrap();
        assert_eq!(list.len(), 5);
        for id in &ids {
            assert!(list.contains(id));
        }

        store.delete_blob(&ids[0]).unwrap();
        let list = store.list_blobs().unwrap();
        assert_eq!(list.len(), 4);
        assert!(!list.contains(&ids[0]));
    }

    #[test]
    fn blob_size_queries() {
        let mut store = BlobStorage::new();
        let cases: Vec<Vec<u8>> =
            vec![vec![], b"Small".to_vec(), vec![0u8; 1024], vec![0u8; 10000]];
        for data in cases {
            let id = store.store_blob(data.clone()).unwrap();
            assert_eq!(store.blob_size(&id).unwrap(), Some(data.len()));
        }
    }

    #[test]
    fn persistence_invariants() {
        let mut store = BlobStorage::new();
        let data = b"persistent".to_vec();
        let id = store.store_blob(data.clone()).unwrap();
        for _ in 0..10 {
            assert_eq!(store.retrieve_blob(&id).unwrap().unwrap(), data);
            assert!(store.blob_exists(&id).unwrap());
            assert_eq!(store.blob_size(&id).unwrap(), Some(data.len()));
        }
    }

    #[test]
    fn binary_data_preserved() {
        let mut store = BlobStorage::new();
        let cases: Vec<Vec<u8>> = vec![
            vec![0u8; 100],
            vec![255u8; 100],
            (0..=255u8).cycle().take(1000).collect(),
            vec![0xDE, 0xAD, 0xBE, 0xEF],
            b"\x00\x01\x02\x03\xFF\xFE\xFD\xFC".to_vec(),
        ];
        for data in cases {
            let id = store.store_blob(data.clone()).unwrap();
            assert_eq!(store.retrieve_blob(&id).unwrap().unwrap(), data);
            assert_eq!(store.blob_size(&id).unwrap(), Some(data.len()));
        }
    }
}
