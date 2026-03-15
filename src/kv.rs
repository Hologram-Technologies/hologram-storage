use std::collections::HashMap;
use std::hash::Hash;

use crate::error::StorageError;

/// Generic key-value storage backed by a `HashMap`.
#[derive(Debug)]
pub struct KvStorage<K: Eq + Hash, V> {
    data: HashMap<K, V>,
}

impl<K: Eq + Hash, V> Default for KvStorage<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Eq + Hash, V> KvStorage<K, V> {
    pub fn new() -> Self {
        Self {
            data: HashMap::new(),
        }
    }

    pub fn put(&mut self, key: K, value: V) -> Result<(), StorageError> {
        self.data.insert(key, value);
        Ok(())
    }

    pub fn get(&self, key: &K) -> Result<Option<&V>, StorageError> {
        Ok(self.data.get(key))
    }

    pub fn delete(&mut self, key: &K) -> Result<bool, StorageError> {
        Ok(self.data.remove(key).is_some())
    }

    pub fn exists(&self, key: &K) -> Result<bool, StorageError> {
        Ok(self.data.contains_key(key))
    }

    pub fn clear(&mut self) -> Result<(), StorageError> {
        self.data.clear();
        Ok(())
    }

    pub fn size(&self) -> Result<usize, StorageError> {
        Ok(self.data.len())
    }

    pub fn is_empty(&self) -> Result<bool, StorageError> {
        Ok(self.data.is_empty())
    }
}

impl<K: Eq + Hash + Clone, V> KvStorage<K, V> {
    pub fn keys(&self) -> Result<Vec<K>, StorageError> {
        Ok(self.data.keys().cloned().collect())
    }
}

impl<K: Eq + Hash, V: Clone> KvStorage<K, V> {
    pub fn values(&self) -> Result<Vec<V>, StorageError> {
        Ok(self.data.values().cloned().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_store_invariants() {
        let store: KvStorage<String, String> = KvStorage::new();
        assert!(store.is_empty().unwrap());
        assert_eq!(store.size().unwrap(), 0);
        assert!(store.keys().unwrap().is_empty());
        assert!(store.values().unwrap().is_empty());
    }

    #[test]
    fn put_get_delete() {
        let mut store = KvStorage::new();
        let key = "test_key".to_string();
        let value = "test_value".to_string();

        assert_eq!(store.get(&key).unwrap(), None);
        assert!(!store.exists(&key).unwrap());

        store.put(key.clone(), value.clone()).unwrap();
        assert_eq!(store.get(&key).unwrap(), Some(&value));
        assert!(store.exists(&key).unwrap());
        assert!(!store.is_empty().unwrap());
        assert_eq!(store.size().unwrap(), 1);

        assert!(store.delete(&key).unwrap());
        assert_eq!(store.get(&key).unwrap(), None);
        assert!(!store.exists(&key).unwrap());
        assert!(store.is_empty().unwrap());

        assert!(!store.delete(&key).unwrap());
    }

    #[test]
    fn overwrite_behavior() {
        let mut store = KvStorage::new();
        store.put("k".to_string(), "v1".to_string()).unwrap();
        store.put("k".to_string(), "v2".to_string()).unwrap();
        assert_eq!(
            store.get(&"k".to_string()).unwrap(),
            Some(&"v2".to_string())
        );
        assert_eq!(store.size().unwrap(), 1);
    }

    #[test]
    fn multiple_keys() {
        let mut store = KvStorage::new();
        for i in 0..3 {
            store.put(format!("key{i}"), format!("value{i}")).unwrap();
        }
        assert_eq!(store.size().unwrap(), 3);

        store.delete(&"key1".to_string()).unwrap();
        assert_eq!(store.size().unwrap(), 2);
        assert!(!store.exists(&"key1".to_string()).unwrap());
        assert!(store.exists(&"key0".to_string()).unwrap());
        assert!(store.exists(&"key2".to_string()).unwrap());
    }

    #[test]
    fn clear_operation() {
        let mut store = KvStorage::new();
        for i in 0..5 {
            store.put(format!("key{i}"), format!("value{i}")).unwrap();
        }
        assert_eq!(store.size().unwrap(), 5);
        store.clear().unwrap();
        assert_eq!(store.size().unwrap(), 0);
        assert!(store.is_empty().unwrap());
        assert!(store.keys().unwrap().is_empty());
        assert!(store.values().unwrap().is_empty());
    }

    #[test]
    fn size_consistency() {
        let mut store = KvStorage::new();
        for i in 0..10 {
            store.put(format!("key{i}"), format!("value{i}")).unwrap();
            assert_eq!(store.size().unwrap(), i + 1);
            assert_eq!(store.keys().unwrap().len(), i + 1);
            assert_eq!(store.values().unwrap().len(), i + 1);
        }
    }

    #[test]
    fn key_isolation() {
        let mut store = KvStorage::new();
        store.put("k1".to_string(), "shared".to_string()).unwrap();
        store.put("k2".to_string(), "shared".to_string()).unwrap();
        store.delete(&"k1".to_string()).unwrap();
        assert_eq!(store.get(&"k1".to_string()).unwrap(), None);
        assert_eq!(
            store.get(&"k2".to_string()).unwrap(),
            Some(&"shared".to_string())
        );
    }

    #[test]
    fn empty_values() {
        let mut store = KvStorage::new();
        store.put("k".to_string(), "".to_string()).unwrap();
        assert_eq!(store.get(&"k".to_string()).unwrap(), Some(&"".to_string()));
        assert!(store.exists(&"k".to_string()).unwrap());
        assert_eq!(store.size().unwrap(), 1);
    }
}
