//! Conformance test suite for type-generic-storage
//!
//! Tests that implementations satisfy the contract invariants.

use std::collections::HashMap;
use std::fmt::Debug;
use std::hash::Hash;

/// Trait that implementations must satisfy for conformance testing.
pub trait TypeGenericStorageConformance<K, V> {
    type Instance: TypeGenericStorage<K, V>;
    fn create_instance() -> Self::Instance;
}

/// Core trait defining type-generic storage operations.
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

#[cfg(test)]
mod tests {
    use super::*;

    // Mock implementation for testing
    struct MockStorage<K, V> {
        data: HashMap<K, V>,
        fail_operations: bool,
    }

    impl<K: Hash + Eq, V> MockStorage<K, V> {
        fn new() -> Self {
            Self {
                data: HashMap::new(),
                fail_operations: false,
            }
        }

        fn set_fail_operations(&mut self, fail: bool) {
            self.fail_operations = fail;
        }
    }

    #[derive(Debug)]
    struct MockError;

    impl<K: Hash + Eq, V> TypeGenericStorage<K, V> for MockStorage<K, V> {
        type Error = MockError;

        fn insert(&mut self, key: K, value: V) -> Result<Option<V>, Self::Error> {
            if self.fail_operations {
                return Err(MockError);
            }
            Ok(self.data.insert(key, value))
        }

        fn get(&self, key: &K) -> Result<Option<&V>, Self::Error> {
            if self.fail_operations {
                return Err(MockError);
            }
            Ok(self.data.get(key))
        }

        fn get_mut(&mut self, key: &K) -> Result<Option<&mut V>, Self::Error> {
            if self.fail_operations {
                return Err(MockError);
            }
            Ok(self.data.get_mut(key))
        }

        fn remove(&mut self, key: &K) -> Result<Option<V>, Self::Error> {
            if self.fail_operations {
                return Err(MockError);
            }
            Ok(self.data.remove(key))
        }

        fn contains_key(&self, key: &K) -> Result<bool, Self::Error> {
            if self.fail_operations {
                return Err(MockError);
            }
            Ok(self.data.contains_key(key))
        }

        fn len(&self) -> usize {
            self.data.len()
        }

        fn is_empty(&self) -> bool {
            self.data.is_empty()
        }

        fn clear(&mut self) -> Result<(), Self::Error> {
            if self.fail_operations {
                return Err(MockError);
            }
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

    struct MockConformance;

    impl TypeGenericStorageConformance<String, i32> for MockConformance {
        type Instance = MockStorage<String, i32>;
        
        fn create_instance() -> Self::Instance {
            MockStorage::new()
        }
    }

    // lexicon::tag("conformance.empty_storage_invariants")
    #[test]
    fn test_empty_storage_invariants() {
        let storage = MockConformance::create_instance();
        
        assert_eq!(storage.len(), 0);
        assert!(storage.is_empty());
        assert!(storage.get(&"key".to_string()).unwrap().is_none());
        assert!(!storage.contains_key(&"key".to_string()).unwrap());
    }

    // lexicon::tag("conformance.insert_retrieve_invariant")
    #[test]
    fn test_insert_retrieve_invariant() {
        let mut storage = MockConformance::create_instance();
        let key = "test_key".to_string();
        let value = 42;

        let prev = storage.insert(key.clone(), value).unwrap();
        assert!(prev.is_none());

        let retrieved = storage.get(&key).unwrap();
        assert_eq!(retrieved, Some(&value));
        assert!(storage.contains_key(&key).unwrap());
        assert_eq!(storage.len(), 1);
        assert!(!storage.is_empty());
    }

    // lexicon::tag("conformance.insert_overwrite_behavior")
    #[test]
    fn test_insert_overwrite_behavior() {
        let mut storage = MockConformance::create_instance();
        let key = "key".to_string();

        let prev1 = storage.insert(key.clone(), 10).unwrap();
        assert!(prev1.is_none());
        assert_eq!(storage.len(), 1);

        let prev2 = storage.insert(key.clone(), 20).unwrap();
        assert_eq!(prev2, Some(10));
        assert_eq!(storage.len(), 1);

        let current = storage.get(&key).unwrap();
        assert_eq!(current, Some(&20));
    }

    // lexicon::tag("conformance.remove_behavior")
    #[test]
    fn test_remove_behavior() {
        let mut storage = MockConformance::create_instance();
        let key = "key".to_string();

        storage.insert(key.clone(), 42).unwrap();
        assert_eq!(storage.len(), 1);

        let removed = storage.remove(&key).unwrap();
        assert_eq!(removed, Some(42));
        assert_eq!(storage.len(), 0);
        assert!(storage.is_empty());

        let removed_again = storage.remove(&key).unwrap();
        assert!(removed_again.is_none());
    }

    // lexicon::tag("conformance.mutable_reference_behavior")
    #[test]
    fn test_mutable_reference_behavior() {
        let mut storage = MockConformance::create_instance();
        let key = "key".to_string();

        storage.insert(key.clone(), 10).unwrap();

        let value_ref = storage.get_mut(&key).unwrap();
        assert!(value_ref.is_some());
        *value_ref.unwrap() = 20;

        let retrieved = storage.get(&key).unwrap();
        assert_eq!(retrieved, Some(&20));
    }

    // lexicon::tag("conformance.clear_operation")
    #[test]
    fn test_clear_operation() {
        let mut storage = MockConformance::create_instance();

        storage.insert("key1".to_string(), 1).unwrap();
        storage.insert("key2".to_string(), 2).unwrap();
        assert_eq!(storage.len(), 2);

        storage.clear().unwrap();
        assert_eq!(storage.len(), 0);
        assert!(storage.is_empty());
        assert!(!storage.contains_key(&"key1".to_string()).unwrap());
    }

    // lexicon::tag("conformance.iterator_consistency")
    #[test]
    fn test_iterator_consistency() {
        let mut storage = MockConformance::create_instance();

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

        for (key, value) in items {
            assert!(keys.contains(&key));
            assert!(values.contains(&value));
            assert_eq!(storage.get(key).unwrap(), Some(value));
        }
    }

    // lexicon::tag("conformance.nonexistent_key_behavior")
    #[test]
    fn test_nonexistent_key_behavior() {
        let mut storage = MockConformance::create_instance();
        let nonexistent_key = "nonexistent".to_string();

        assert!(storage.get(&nonexistent_key).unwrap().is_none());
        assert!(storage.get_mut(&nonexistent_key).unwrap().is_none());
        assert!(storage.remove(&nonexistent_key).unwrap().is_none());
        assert!(!storage.contains_key(&nonexistent_key).unwrap());
    }

    // lexicon::tag("conformance.multiple_operations_sequence")
    #[test]
    fn test_multiple_operations_sequence() {
        let mut storage = MockConformance::create_instance();

        storage.insert("key1".to_string(), 100).unwrap();
        storage.insert("key2".to_string(), 200).unwrap();
        assert_eq!(storage.len(), 2);

        storage.remove(&"key1".to_string()).unwrap();
        assert_eq!(storage.len(), 1);
        assert!(storage.contains_key(&"key2".to_string()).unwrap());

        storage.insert("key3".to_string(), 300).unwrap();
        assert_eq!(storage.len(), 2);

        let final_items: Vec<_> = storage.iter().collect();
        assert_eq!(final_items.len(), 2);
    }

    // lexicon::tag("conformance.error_handling_invariants")
    #[test]
    fn test_error_handling_invariants() {
        let mut storage = MockStorage::<String, i32>::new();
        
        storage.insert("key".to_string(), 42).unwrap();
        assert_eq!(storage.len(), 1);

        storage.set_fail_operations(true);

        assert!(storage.get(&"key".to_string()).is_err());
        assert!(storage.insert("new_key".to_string(), 100).is_err());
        assert!(storage.remove(&"key".to_string()).is_err());
        assert!(storage.contains_key(&"key".to_string()).is_err());
        assert!(storage.clear().is_err());

        assert_eq!(storage.len(), 1);
    }

    // lexicon::tag("conformance.type_safety_edge_cases")
    #[test]
    fn test_type_safety_edge_cases() {
        let mut storage = MockStorage::<i32, String>::new();

        storage.insert(0, "zero".to_string()).unwrap();
        storage.insert(-1, "negative".to_string()).unwrap();
        storage.insert(i32::MAX, "max".to_string()).unwrap();
        storage.insert(i32::MIN, "min".to_string()).unwrap();

        assert_eq!(storage.len(), 4);
        assert_eq!(storage.get(&0).unwrap(), Some(&"zero".to_string()));
        assert_eq!(storage.get(&i32::MAX).unwrap(), Some(&"max".to_string()));
    }

    // lexicon::tag("conformance.empty_value_handling")
    #[test]
    fn test_empty_value_handling() {
        let mut storage = MockStorage::<String, String>::new();

        let empty_string = String::new();
        storage.insert("empty".to_string(), empty_string.clone()).unwrap();

        let retrieved = storage.get(&"empty".to_string()).unwrap();
        assert_eq!(retrieved, Some(&empty_string));
        assert!(retrieved.unwrap().is_empty());
    }

    // lexicon::tag("conformance.length_consistency")
    #[test]
    fn test_length_consistency() {
        let mut storage = MockConformance::create_instance();

        assert_eq!(storage.len(), 0);
        assert!(storage.is_empty());

        storage.insert("1".to_string(), 1).unwrap();
        assert_eq!(storage.len(), 1);
        assert!(!storage.is_empty());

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