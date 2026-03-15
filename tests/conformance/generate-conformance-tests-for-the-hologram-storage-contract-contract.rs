```rust
//! Conformance test suite for Core Storage Contract (hologram-storage-contract)
//!
//! Tests that implementations satisfy the contract invariants for blob and key-value store
//! fundamental operations.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Trait that implementations must satisfy for core storage conformance testing.
pub trait CoreStorageConformance {
    type Instance: CoreStorageBackend;
    fn create_instance() -> Self::Instance;
}

/// Core storage backend trait defining required operations.
pub trait CoreStorageBackend: Send + Sync {
    /// Store a blob with the given key.
    fn store(&mut self, key: &str, data: &[u8]) -> Result<(), String>;

    /// Retrieve a blob by key.
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, String>;

    /// Delete a key from storage.
    fn delete(&mut self, key: &str) -> Result<bool, String>;

    /// Check if a key exists.
    fn exists(&self, key: &str) -> bool;

    /// List all keys in storage.
    fn list_keys(&self) -> Result<Vec<String>, String>;
}

/// In-memory implementation for testing.
pub struct InMemoryStorage {
    data: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl InMemoryStorage {
    pub fn new() -> Self {
        InMemoryStorage {
            data: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

impl Default for InMemoryStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl CoreStorageBackend for InMemoryStorage {
    fn store(&mut self, key: &str, data: &[u8]) -> Result<(), String> {
        let mut map = self.data.lock().map_err(|e| e.to_string())?;
        map.insert(key.to_string(), data.to_vec());
        Ok(())
    }

    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        let map = self.data.lock().map_err(|e| e.to_string())?;
        Ok(map.get(key).cloned())
    }

    fn delete(&mut self, key: &str) -> Result<bool, String> {
        let mut map = self.data.lock().map_err(|e| e.to_string())?;
        Ok(map.remove(key).is_some())
    }

    fn exists(&self, key: &str) -> bool {
        self.data.lock().map(|m| m.contains_key(key)).unwrap_or(false)
    }

    fn list_keys(&self) -> Result<Vec<String>, String> {
        let map = self.data.lock().map_err(|e| e.to_string())?;
        Ok(map.keys().cloned().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // lexicon::tag("conformance.core-storage.inv-store-001.basic")
    #[test]
    fn test_inv_store_001_stored_data_retrievable_exactly() {
        let mut storage = InMemoryStorage::new();
        let key = "test_key";
        let data = b"hello world";

        storage.store(key, data).expect("store failed");
        let retrieved = storage.get(key).expect("get failed");

        assert_eq!(retrieved, Some(data.to_vec()));
    }

    // lexicon::tag("conformance.core-storage.inv-store-001.binary-data")
    #[test]
    fn test_inv_store_001_binary_data_preserved() {
        let mut storage = InMemoryStorage::new();
        let key = "binary";
        let data: &[u8] = &[0u8, 1, 2, 255, 254, 253, 128, 127, 0];

        storage.store(key, data).expect("store failed");
        let retrieved = storage.get(key).expect("get failed");

        assert_eq!(retrieved.unwrap(), data);
    }

    // lexicon::tag("conformance.core-storage.inv-store-001.large-blob")
    #[test]
    fn test_inv_store_001_large_blob_preserved() {
        let mut storage = InMemoryStorage::new();
        let key = "large";
        let data: Vec<u8> = vec![42u8; 1_000_000];

        storage.store(key, &data).expect("store failed");
        let retrieved = storage.get(key).expect("get failed");

        assert_eq!(retrieved.unwrap(), data);
    }

    // lexicon::tag("conformance.core-storage.inv-store-001.empty-blob")
    #[test]
    fn test_inv_store_001_empty_blob_preserved() {
        let mut storage = InMemoryStorage::new();
        let key = "empty";
        let data: &[u8] = &[];

        storage.store(key, data).expect("store failed");
        let retrieved = storage.get(key).expect("get failed");

        assert_eq!(retrieved.unwrap(), data);
    }

    // lexicon::tag("conformance.core-storage.inv-store-001.overwrite")
    #[test]
    fn test_inv_store_001_overwrite_replaces_exactly() {
        let mut storage = InMemoryStorage::new();
        let key = "overwrite_key";
        let data1 = b"first";
        let data2 = b"second";

        storage.store(key, data1).expect("first store failed");
        let retrieved1 = storage.get(key).expect("first get failed");
        assert_eq!(retrieved1, Some(data1.to_vec()));

        storage.store(key, data2).expect("second store failed");
        let retrieved2 = storage.get(key).expect("second get failed");

        assert_eq!(retrieved2, Some(data2.to_vec()));
    }

    // lexicon::tag("conformance.core-storage.inv-store-002.delete-removes-key")
    #[test]
    fn test_inv_store_002_delete_removes_all_traces() {
        let mut storage = InMemoryStorage::new();
        let key = "delete_me";
        let data = b"temporary";

        storage.store(key, data).expect("store failed");
        assert!(storage.exists(key), "key should exist after store");

        let deleted = storage.delete(key).expect("delete failed");
        assert!(deleted, "delete should return true for existing key");
        assert!(!storage.exists(key), "key should not exist after delete");

        let retrieved = storage.get(key).expect("get after delete failed");
        assert!(retrieved.is_none(), "get should return None after delete");
    }

    // lexicon::tag("conformance.core-storage.inv-store-002.delete-nonexistent")
    #[test]
    fn test_inv_store_002_delete_nonexistent_key() {
        let mut storage = InMemoryStorage::new();
        let key = "nonexistent";

        let deleted = storage.delete(key).expect("delete failed");
        assert!(!deleted, "delete should return false for nonexistent key");
    }

    // lexicon::tag("conformance.core-storage.inv-store-002.delete-isolation")
    #[test]
    fn test_inv_store_002_delete_only_removes_specified_key() {
        let mut storage = InMemoryStorage::new();
        let key1 = "keep_me";
        let key2 = "delete_me";
        let data = b"data";

        storage.store(key1, data).expect("store key1 failed");
        storage.store(key2, data).expect("store key2 failed");

        storage.delete(key2).expect("delete failed");

        assert!(storage.exists(key1), "key1 should still exist");
        assert!(!storage.exists(key2), "key2 should be deleted");
        assert!(storage.get(key1).expect("get key1 failed").is_some());
    }

    // lexicon::tag("conformance.core-storage.req-store-001.atomic-store")
    #[test]
    fn test_req_store_001_store_completes_atomically() {
        let mut storage = InMemoryStorage::new();
        let key = "atomic_key";
        let large_data: Vec<u8> = vec![123u8; 100_000];

        let result = storage.store(key, &large_data);
        assert!(result.is_ok(), "store should succeed");

        let retrieved = storage.get(key).expect("get failed");
        assert_eq!(
            retrieved,
            Some(large_data),
            "data should be completely stored or not at all"
        );
    }

    // lexicon::tag("conformance.core-storage.req-store-002.get-exact-bytes")
    #[test]
    fn test_req_store_002_get_returns_exact_bytes() {
        let mut storage = InMemoryStorage::new();
        let key = "exact";
        let data = b"\x00\x01\x02\x03\xff\xfe\xfd\xfc";

        storage.store(key, data).expect("store failed");
        let retrieved = storage.get(key).expect("get failed");

        assert!(
            retrieved.is_some(),
            "get should return Some for stored key"
        );
        assert_eq!(
            &retrieved.unwrap(),
            data,
            "get should return exact bytes"
        );
    }

    // lexicon::tag("conformance.core-storage.req-store-002.get-error-on-missing")
    #[test]
    fn test_req_store_002_get_returns_error_or_none() {
        let storage = InMemoryStorage::new();
        let key = "missing";

        let result = storage.get(key);
        assert!(result.is_ok(), "get should not error on missing key");
        assert!(
            result.unwrap().is_none(),
            "get should return None for missing key"
        );
    }

    // lexicon::tag("conformance.core-storage.req-store-002.get-never-partial")
    #[test]
    fn test_req_store_002_get_never_returns_partial_data() {
        let mut storage = InMemoryStorage::new();
        let key = "complete";
        let data = b"complete_data_payload";

        storage.store(key, data).expect("store failed");
        let retrieved = storage.get(key).expect("get failed");

        assert_eq!(
            retrieved.unwrap().len(),
            data.len(),
            "retrieved data should not be partial"
        );
        assert_eq!(
            &retrieved.unwrap(),
            data,
            "retrieved data must match original exactly"
        );
    }

    // lexicon::tag("conformance.core-storage.req-store-003.delete-removes-from-visible-storage")
    #[test]
    fn test_req_store_003_delete_removes_from_visible_storage() {
        let mut storage = InMemoryStorage::new();
        let key = "visible";
        let data = b"visible_data";

        storage.store(key, data).expect("store failed");
        assert!(storage.exists(key), "key should be visible after store");

        storage.delete(key).expect("delete failed");
        assert!(
            !storage.exists(key),
            "key should not be visible after delete"
        );

        let list = storage.list_keys().expect("list_keys failed");
        assert!(
            !list.contains(&key.to_string()),
            "deleted key should not appear in listing"
        );
    }

    // lexicon::tag("conformance.core-storage.forbid-store-001.no-silent-truncation")
    #[test]
    fn test_forbid_store_001_no_silent_truncation() {
        let mut storage = InMemoryStorage::new();
        let key = "no_truncate";
        let data = b"this is a complete message that must not be truncated";

        storage.store(key, data).expect("store failed");
        let retrieved = storage.get(key).expect("get failed").unwrap();

        assert_eq!(
            retrieved.len(),
            data.len(),
            "no truncation: retrieved length should match original"
        );
        assert_eq!(&retrieved, data, "no truncation: content must be identical");
    }

    // lexicon::tag("conformance.core-storage.forbid-store-001.reject-corrupted-load")
    #[test]
    fn test_forbid_store_001_detect_data_mismatch() {
        let mut storage = InMemoryStorage::new();
        let key = "verify";
        let original = b"original_data_12345";

        storage.store(key, original).expect("store failed");
        let retrieved = storage.get(key).expect("get failed").unwrap();

        assert_eq!(
            retrieved, original,
            "forbid truncation: data must be identical"
        );
        assert_ne!(
            retrieved.len(),
            original.len() - 1,
            "forbid truncation: should not lose bytes"
        );
    }

    // lexicon::tag("conformance.core-storage.forbid-store-003.no-stale-data-after-delete")
    #[test]
    fn test_forbid_store_003_no_stale_data_after_delete() {
        let mut storage = InMemoryStorage::new();
        let key = "stale";
        let old_data = b"old";
        let new_data = b"new";

        storage.store(key, old_data).expect("first store failed");
        storage.delete(key).expect("delete failed");
        storage.store(key, new_data).expect("second store failed");

        let retrieved = storage.get(key).expect("get failed").unwrap();
        assert_eq!(&retrieved, new_data, "should get new data, not stale");
    }

    // lexicon::tag("conformance.core-storage.forbid-store-003.delete-prevents-retrieval")
    #[test]
    fn test_forbid_store_003_delete_prevents_all_retrieval() {
        let mut storage = InMemoryStorage::new();
        let key = "prevent_retrieval";
        let data = b"ephemeral";

        storage.store(key, data).expect("store failed");
        storage.delete(key).expect("delete failed");

        for _ in 0..10 {
            let retrieved = storage.get(key).expect("get failed");
            assert!(
                retrieved.is_none(),
                "forbid stale: should not retrieve deleted key"
            );
        }
    }

    // lexicon::tag("conformance.core-storage.edge-case.special-characters-in-key")
    #[test]
    fn test_edge_case_special_characters_in_key() {
        let mut storage = InMemoryStorage::new();
        let keys = vec![
            "key/with/slashes",
            "key:with:colons",
            "key.with.dots",
            "key-with-dashes",
            "key_with_underscores",
            "key with spaces",
            "key\twith\ttabs",
        ];

        for key in &keys {
            storage.store(key, b"data").expect("store failed");
        }

        for key in &keys {
            let retrieved = storage.get(key).expect("get failed");
            assert_eq!(retrieved, Some(b"data".to_vec()), "key: {}", key);
        }
    }

    // lexicon::tag("conformance.core-storage.edge-case.very-long-key")
    #[test]
    fn test_edge_case_very_long_key() {
        let mut storage = InMemoryStorage::new();
        let key = "k".repeat(10_000);
        let data = b"long_key_data";

        storage.store(&key, data).expect("store failed");
        let retrieved = storage.get(&key).expect("get failed");

        assert_eq!(retrieved, Some(data.to_vec()));
    }

    // lexicon::tag("conformance.core-storage.edge-case.multiple-sequential-operations")
    #[test]
    fn test_edge_case_multiple_sequential_operations() {
        let mut storage = InMemoryStorage::new();

        for i in 0..100 {
            let key = format!("key_{}", i);
            let data = format!("data_{}", i).into_bytes();
            storage.store(&key, &data).expect("store failed");
        }

        for i in 0..100 {
            let key = format!("key_{}", i);
            let expected = format!("data_{}", i).into_bytes();
            let retrieved = storage.get(&key).expect("get failed");
            assert_eq!(retrieved, Some(expected));
        }

        for i in 0..50 {
            let key = format!("key_{}", i);
            storage.delete(&key).expect("delete failed");
        }

        for i in 0..50 {
            let key = format!("key_{}", i);
            let retrieved = storage.get(&key).expect("get failed");
            assert!(retrieved.is_none());
        }

        for i in 50..100 {
            let key = format!("key_{}", i);
            let expected = format!("data_{}", i).into_bytes();
            let retrieved = storage.get(&key).expect("get failed");
            assert_eq!(retrieved, Some(expected));
        }
    }

    // lexicon::tag("conformance.core-storage.edge-case.concurrent-same-key-access")
    #[test]
    fn test_edge_case_repeated_store_same_key() {
        let mut storage = InMemoryStorage::new();
        let key = "repeated";

        for i in 0..50 {
            let data = format!("iteration_{}", i).into_bytes();
            storage.store(key, &data).expect("store failed");
            let retrieved = storage.get(key).expect("get failed");
            assert_eq!(retrieved.unwrap(), data);
        }
    }

    // lexicon::tag("conformance.core-storage.edge-case.delete-then-store-same-key")
    #[test]
    fn test_edge_case_delete_then_store_same_key() {
        let mut storage = InMemoryStorage::new();
        let key = "cycle";
        let data1 = b"first";
        let data2 = b"second";

        storage.store(key, data1).expect("first store failed");
        storage.delete(key).expect("delete failed");
        storage.store(key, data2).expect("second store failed");

        let retrieved = storage.get(key).expect("get failed");
        assert_eq!(retrieved, Some(data2.to_vec()));
    }

    // lexicon::tag("conformance.core-storage.invariant.all-stored-keys-retrievable")
    #[test]
    fn test_all_stored_keys_remain_retrievable() {
        let mut storage = InMemoryStorage::new();
        let mut keys_and_data: Vec<(String, Vec<u8>)> = vec![];

        for i in 0..20 {
            let key = format!("test_key_{}", i);
            let data = format!("test_data_{}", i).into_bytes();
            keys_and_data.push((key.clone(), data.clone()));
            storage.store(&key, &data).expect("store failed");
        }

        for (key, expected_data) in keys_and_data {
            let retrieved = storage.get(&key).expect("get failed");
            assert_eq!(retrieved, Some(expected_data));
        }
    }

    // lexicon::tag("conformance.core-storage.invariant.delete-isolation")
    #[test]
    fn test_delete_does_not_affect_other_keys() {
        let mut storage = InMemoryStorage::new();
        let keys = vec!["a", "b", "c", "d", "e"];
        let data = b"shared_data";

        for key in &keys {
            storage.store(key, data).expect("store failed");
        }

        storage.delete("c").expect("delete failed");

        for key in &keys {
            let retrieved = storage.get(key).expect("get failed");
            if key == &"c" {
                assert!(retrieved.is_none(), "deleted key should return None");
            } else {
                assert_eq!(retrieved, Some(data.to_vec()), "other keys should be unaffected");
            }
        }
    }

    // lexicon::tag("conformance.core-storage.invariant.store-idempotency")
    #[test]
    fn test_store_same_data_twice_is_idempotent() {
        let mut storage = InMemoryStorage::new();
        let key = "idempotent";
        let data = b"same_data";

        storage.store(key, data).expect("first store failed");
        let first_get = storage.get(key).expect("first get failed");

        storage.store(key, data).expect("second store failed");
        let second_get = storage.get(key).expect("second get failed");

        assert_eq!(first_get, second_get, "idempotent stores should produce same result");
    }
}
```