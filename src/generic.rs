use std::collections::HashMap;
use std::fmt::Debug;
use std::hash::Hash;

/// Type-generic storage trait returning references.
pub trait TypeGenericStorage<K, V> {
    type Error: Debug;

    fn insert(&mut self, key: K, value: V) -> Result<Option<V>, Self::Error>;
    fn get(&self, key: &K) -> Result<Option<&V>, Self::Error>;
    fn get_mut(&mut self, key: &K) -> Result<Option<&mut V>, Self::Error>;
    fn remove(&mut self, key: &K) -> Result<Option<V>, Self::Error>;
    fn contains_key(&self, key: &K) -> Result<bool, Self::Error>;
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool;
    fn clear(&mut self) -> Result<(), Self::Error>;
    fn keys(&self) -> Box<dyn Iterator<Item = &K> + '_>;
    fn values(&self) -> Box<dyn Iterator<Item = &V> + '_>;
    fn iter(&self) -> Box<dyn Iterator<Item = (&K, &V)> + '_>;
}

/// In-memory implementation of `TypeGenericStorage`.
#[derive(Debug)]
pub struct InMemoryGenericStorage<K: Eq + Hash, V> {
    data: HashMap<K, V>,
}

impl<K: Eq + Hash, V> Default for InMemoryGenericStorage<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Eq + Hash, V> InMemoryGenericStorage<K, V> {
    pub fn new() -> Self {
        Self {
            data: HashMap::new(),
        }
    }
}

#[derive(Debug)]
pub struct GenericStorageError;

impl std::fmt::Display for GenericStorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "generic storage operation failed")
    }
}

impl std::error::Error for GenericStorageError {}

impl<K: Eq + Hash, V> TypeGenericStorage<K, V> for InMemoryGenericStorage<K, V> {
    type Error = GenericStorageError;

    fn insert(&mut self, key: K, value: V) -> Result<Option<V>, Self::Error> {
        Ok(self.data.insert(key, value))
    }

    fn get(&self, key: &K) -> Result<Option<&V>, Self::Error> {
        Ok(self.data.get(key))
    }

    fn get_mut(&mut self, key: &K) -> Result<Option<&mut V>, Self::Error> {
        Ok(self.data.get_mut(key))
    }

    fn remove(&mut self, key: &K) -> Result<Option<V>, Self::Error> {
        Ok(self.data.remove(key))
    }

    fn contains_key(&self, key: &K) -> Result<bool, Self::Error> {
        Ok(self.data.contains_key(key))
    }

    fn len(&self) -> usize {
        self.data.len()
    }

    fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    fn clear(&mut self) -> Result<(), Self::Error> {
        self.data.clear();
        Ok(())
    }

    fn keys(&self) -> Box<dyn Iterator<Item = &K> + '_> {
        Box::new(self.data.keys())
    }

    fn values(&self) -> Box<dyn Iterator<Item = &V> + '_> {
        Box::new(self.data.values())
    }

    fn iter(&self) -> Box<dyn Iterator<Item = (&K, &V)> + '_> {
        Box::new(self.data.iter())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_storage_invariants() {
        let storage: InMemoryGenericStorage<String, i32> = InMemoryGenericStorage::new();
        assert_eq!(storage.len(), 0);
        assert!(storage.is_empty());
        assert!(storage.get(&"key".to_string()).unwrap().is_none());
        assert!(!storage.contains_key(&"key".to_string()).unwrap());
    }

    #[test]
    fn insert_retrieve() {
        let mut storage: InMemoryGenericStorage<String, i32> = InMemoryGenericStorage::new();
        let prev = storage.insert("key".to_string(), 42).unwrap();
        assert!(prev.is_none());
        assert_eq!(storage.get(&"key".to_string()).unwrap(), Some(&42));
        assert!(storage.contains_key(&"key".to_string()).unwrap());
        assert_eq!(storage.len(), 1);
        assert!(!storage.is_empty());
    }

    #[test]
    fn insert_overwrite() {
        let mut storage: InMemoryGenericStorage<String, i32> = InMemoryGenericStorage::new();
        storage.insert("k".to_string(), 10).unwrap();
        let prev = storage.insert("k".to_string(), 20).unwrap();
        assert_eq!(prev, Some(10));
        assert_eq!(storage.get(&"k".to_string()).unwrap(), Some(&20));
        assert_eq!(storage.len(), 1);
    }

    #[test]
    fn remove_behavior() {
        let mut storage: InMemoryGenericStorage<String, i32> = InMemoryGenericStorage::new();
        storage.insert("k".to_string(), 42).unwrap();
        let removed = storage.remove(&"k".to_string()).unwrap();
        assert_eq!(removed, Some(42));
        assert_eq!(storage.len(), 0);
        assert!(storage.is_empty());
        assert!(storage.remove(&"k".to_string()).unwrap().is_none());
    }

    #[test]
    fn get_mut_behavior() {
        let mut storage: InMemoryGenericStorage<String, i32> = InMemoryGenericStorage::new();
        storage.insert("k".to_string(), 10).unwrap();
        *storage.get_mut(&"k".to_string()).unwrap().unwrap() = 20;
        assert_eq!(storage.get(&"k".to_string()).unwrap(), Some(&20));
    }

    #[test]
    fn clear_operation() {
        let mut storage: InMemoryGenericStorage<String, i32> = InMemoryGenericStorage::new();
        storage.insert("k1".to_string(), 1).unwrap();
        storage.insert("k2".to_string(), 2).unwrap();
        storage.clear().unwrap();
        assert_eq!(storage.len(), 0);
        assert!(storage.is_empty());
        assert!(!storage.contains_key(&"k1".to_string()).unwrap());
    }

    #[test]
    fn iterator_consistency() {
        let mut storage: InMemoryGenericStorage<String, i32> = InMemoryGenericStorage::new();
        storage.insert("a".to_string(), 1).unwrap();
        storage.insert("b".to_string(), 2).unwrap();
        storage.insert("c".to_string(), 3).unwrap();

        let keys: Vec<_> = storage.keys().collect();
        let values: Vec<_> = storage.values().collect();
        let items: Vec<_> = storage.iter().collect();

        assert_eq!(keys.len(), 3);
        assert_eq!(values.len(), 3);
        assert_eq!(items.len(), 3);
        assert_eq!(storage.len(), items.len());
    }

    #[test]
    fn nonexistent_key() {
        let mut storage: InMemoryGenericStorage<String, i32> = InMemoryGenericStorage::new();
        let nk = "nonexistent".to_string();
        assert!(storage.get(&nk).unwrap().is_none());
        assert!(storage.get_mut(&nk).unwrap().is_none());
        assert!(storage.remove(&nk).unwrap().is_none());
        assert!(!storage.contains_key(&nk).unwrap());
    }

    #[test]
    fn length_consistency() {
        let mut storage: InMemoryGenericStorage<String, i32> = InMemoryGenericStorage::new();
        assert_eq!(storage.len(), 0);
        assert!(storage.is_empty());

        storage.insert("1".to_string(), 1).unwrap();
        assert_eq!(storage.len(), 1);
        storage.insert("2".to_string(), 2).unwrap();
        storage.insert("3".to_string(), 3).unwrap();
        assert_eq!(storage.len(), 3);

        storage.remove(&"2".to_string()).unwrap();
        assert_eq!(storage.len(), 2);

        storage.clear().unwrap();
        assert_eq!(storage.len(), 0);
        assert!(storage.is_empty());
    }
}
