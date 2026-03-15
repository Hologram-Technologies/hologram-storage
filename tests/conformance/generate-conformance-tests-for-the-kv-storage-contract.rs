//! Conformance test suite for kv-storage
//!
//! Tests that implementations satisfy the contract invariants.

use std::collections::HashMap;

/// Trait that implementations must satisfy for conformance testing.
pub trait KvStorageConformance {
    type Instance;
    type Key: Clone + Eq + std::hash::Hash;
    type Value: Clone + PartialEq;
    type Error;

    fn create_instance() -> Self::Instance;
    fn put(&mut self, instance: &mut Self::Instance, key: Self::Key, value: Self::Value) -> Result<(), Self::Error>;
    fn get(&self, instance: &Self::Instance, key: &Self::Key) -> Result<Option<Self::Value>, Self::Error>;
    fn delete(&mut self, instance: &mut Self::Instance, key: &Self::Key) -> Result<bool, Self::Error>;
    fn exists(&self, instance: &Self::Instance, key: &Self::Key) -> Result<bool, Self::Error>;
    fn clear(&mut self, instance: &mut Self::Instance) -> Result<(), Self::Error>;
    fn size(&self, instance: &Self::Instance) -> Result<usize, Self::Error>;
    fn is_empty(&self, instance: &Self::Instance) -> Result<bool, Self::Error>;
    fn keys(&self, instance: &Self::Instance) -> Result<Vec<Self::Key>, Self::Error>;
    fn values(&self, instance: &Self::Instance) -> Result<Vec<Self::Value>, Self::Error>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_test<T>() 
    where 
        T: KvStorageConformance,
        T::Key: From<String> + std::fmt::Debug,
        T::Value: From<String> + std::fmt::Debug,
        T::Error: std::fmt::Debug,
    {
        let mut harness = T::create_instance();
        let mut instance = T::create_instance();
        
        // lexicon::tag("conformance.empty_store_invariants")
        assert!(T::is_empty(&harness, &instance).unwrap());
        assert_eq!(T::size(&harness, &instance).unwrap(), 0);
        assert!(T::keys(&harness, &instance).unwrap().is_empty());
        assert!(T::values(&harness, &instance).unwrap().is_empty());
        
        let key = T::Key::from("test_key".to_string());
        let value = T::Value::from("test_value".to_string());
        
        // lexicon::tag("conformance.get_nonexistent_key")
        assert_eq!(T::get(&harness, &instance, &key).unwrap(), None);
        assert!(!T::exists(&harness, &instance, &key).unwrap());
        
        // lexicon::tag("conformance.put_get_invariant")
        T::put(&mut harness, &mut instance, key.clone(), value.clone()).unwrap();
        assert_eq!(T::get(&harness, &instance, &key).unwrap(), Some(value.clone()));
        assert!(T::exists(&harness, &instance, &key).unwrap());
        assert!(!T::is_empty(&harness, &instance).unwrap());
        assert_eq!(T::size(&harness, &instance).unwrap(), 1);
        
        // lexicon::tag("conformance.overwrite_behavior")
        let new_value = T::Value::from("new_value".to_string());
        T::put(&mut harness, &mut instance, key.clone(), new_value.clone()).unwrap();
        assert_eq!(T::get(&harness, &instance, &key).unwrap(), Some(new_value));
        assert_eq!(T::size(&harness, &instance).unwrap(), 1);
        
        // lexicon::tag("conformance.delete_existing_key")
        assert!(T::delete(&mut harness, &mut instance, &key).unwrap());
        assert_eq!(T::get(&harness, &instance, &key).unwrap(), None);
        assert!(!T::exists(&harness, &instance, &key).unwrap());
        assert!(T::is_empty(&harness, &instance).unwrap());
        assert_eq!(T::size(&harness, &instance).unwrap(), 0);
        
        // lexicon::tag("conformance.delete_nonexistent_key")
        assert!(!T::delete(&mut harness, &mut instance, &key).unwrap());
    }

    // lexicon::tag("conformance.multiple_keys")
    #[test]
    fn test_multiple_keys_invariants<T>() 
    where 
        T: KvStorageConformance,
        T::Key: From<String> + std::fmt::Debug + Ord,
        T::Value: From<String> + std::fmt::Debug,
        T::Error: std::fmt::Debug,
    {
        let mut harness = T::create_instance();
        let mut instance = T::create_instance();
        
        let keys = vec![
            T::Key::from("key1".to_string()),
            T::Key::from("key2".to_string()),
            T::Key::from("key3".to_string()),
        ];
        
        let values = vec![
            T::Value::from("value1".to_string()),
            T::Value::from("value2".to_string()),
            T::Value::from("value3".to_string()),
        ];
        
        // Insert multiple key-value pairs
        for (key, value) in keys.iter().zip(values.iter()) {
            T::put(&mut harness, &mut instance, key.clone(), value.clone()).unwrap();
        }
        
        assert_eq!(T::size(&harness, &instance).unwrap(), 3);
        assert!(!T::is_empty(&harness, &instance).unwrap());
        
        // Verify all keys exist and have correct values
        for (key, value) in keys.iter().zip(values.iter()) {
            assert_eq!(T::get(&harness, &instance, key).unwrap(), Some(value.clone()));
            assert!(T::exists(&harness, &instance, key).unwrap());
        }
        
        // Verify keys and values collections
        let stored_keys = T::keys(&harness, &instance).unwrap();
        let stored_values = T::values(&harness, &instance).unwrap();
        assert_eq!(stored_keys.len(), 3);
        assert_eq!(stored_values.len(), 3);
        
        // Delete one key
        assert!(T::delete(&mut harness, &mut instance, &keys[1]).unwrap());
        assert_eq!(T::size(&harness, &instance).unwrap(), 2);
        assert!(!T::exists(&harness, &instance, &keys[1]).unwrap());
        assert_eq!(T::get(&harness, &instance, &keys[1]).unwrap(), None);
        
        // Other keys should still exist
        assert!(T::exists(&harness, &instance, &keys[0]).unwrap());
        assert!(T::exists(&harness, &instance, &keys[2]).unwrap());
    }

    // lexicon::tag("conformance.clear_operation")
    #[test]
    fn test_clear_operation<T>() 
    where 
        T: KvStorageConformance,
        T::Key: From<String> + std::fmt::Debug,
        T::Value: From<String> + std::fmt::Debug,
        T::Error: std::fmt::Debug,
    {
        let mut harness = T::create_instance();
        let mut instance = T::create_instance();
        
        // Add some data
        for i in 0..5 {
            let key = T::Key::from(format!("key{}", i));
            let value = T::Value::from(format!("value{}", i));
            T::put(&mut harness, &mut instance, key, value).unwrap();
        }
        
        assert_eq!(T::size(&harness, &instance).unwrap(), 5);
        assert!(!T::is_empty(&harness, &instance).unwrap());
        
        // Clear all data
        T::clear(&mut harness, &mut instance).unwrap();
        
        assert_eq!(T::size(&harness, &instance).unwrap(), 0);
        assert!(T::is_empty(&harness, &instance).unwrap());
        assert!(T::keys(&harness, &instance).unwrap().is_empty());
        assert!(T::values(&harness, &instance).unwrap().is_empty());
        
        // Verify specific keys don't exist
        for i in 0..5 {
            let key = T::Key::from(format!("key{}", i));
            assert!(!T::exists(&harness, &instance, &key).unwrap());
            assert_eq!(T::get(&harness, &instance, &key).unwrap(), None);
        }
    }

    // lexicon::tag("conformance.size_consistency")
    #[test]
    fn test_size_consistency<T>() 
    where 
        T: KvStorageConformance,
        T::Key: From<String> + std::fmt::Debug,
        T::Value: From<String> + std::fmt::Debug,
        T::Error: std::fmt::Debug,
    {
        let mut harness = T::create_instance();
        let mut instance = T::create_instance();
        
        // Size should match keys length
        for i in 0..10 {
            let key = T::Key::from(format!("key{}", i));
            let value = T::Value::from(format!("value{}", i));
            T::put(&mut harness, &mut instance, key, value).unwrap();
            
            let size = T::size(&harness, &instance).unwrap();
            let keys_len = T::keys(&harness, &instance).unwrap().len();
            let values_len = T::values(&harness, &instance).unwrap().len();
            
            assert_eq!(size, i + 1);
            assert_eq!(size, keys_len);
            assert_eq!(size, values_len);
            assert_eq!(T::is_empty(&harness, &instance).unwrap(), false);
        }
        
        // Test size consistency during deletion
        for i in 0..5 {
            let key = T::Key::from(format!("key{}", i));
            T::delete(&mut harness, &mut instance, &key).unwrap();
            
            let expected_size = 10 - i - 1;
            let actual_size = T::size(&harness, &instance).unwrap();
            let keys_len = T::keys(&harness, &instance).unwrap().len();
            
            assert_eq!(actual_size, expected_size);
            assert_eq!(actual_size, keys_len);
            assert_eq!(T::is_empty(&harness, &instance).unwrap(), expected_size == 0);
        }
    }

    // lexicon::tag("conformance.key_value_isolation")
    #[test]
    fn test_key_value_isolation<T>() 
    where 
        T: KvStorageConformance,
        T::Key: From<String> + std::fmt::Debug,
        T::Value: From<String> + std::fmt::Debug,
        T::Error: std::fmt::Debug,
    {
        let mut harness = T::create_instance();
        let mut instance = T::create_instance();
        
        let key1 = T::Key::from("same_value_key1".to_string());
        let key2 = T::Key::from("same_value_key2".to_string());
        let value = T::Value::from("shared_value".to_string());
        
        // Same value for different keys
        T::put(&mut harness, &mut instance, key1.clone(), value.clone()).unwrap();
        T::put(&mut harness, &mut instance, key2.clone(), value.clone()).unwrap();
        
        assert_eq!(T::get(&harness, &instance, &key1).unwrap(), Some(value.clone()));
        assert_eq!(T::get(&harness, &instance, &key2).unwrap(), Some(value.clone()));
        assert_eq!(T::size(&harness, &instance).unwrap(), 2);
        
        // Deleting one key shouldn't affect the other
        T::delete(&mut harness, &mut instance, &key1).unwrap();
        assert_eq!(T::get(&harness, &instance, &key1).unwrap(), None);
        assert_eq!(T::get(&harness, &instance, &key2).unwrap(), Some(value));
        assert_eq!(T::size(&harness, &instance).unwrap(), 1);
    }

    // lexicon::tag("conformance.exists_consistency")
    #[test]
    fn test_exists_consistency<T>() 
    where 
        T: KvStorageConformance,
        T::Key: From<String> + std::fmt::Debug,
        T::Value: From<String> + std::fmt::Debug,
        T::Error: std::fmt::Debug,
    {
        let mut harness = T::create_instance();
        let mut instance = T::create_instance();
        
        let key = T::Key::from("existence_test".to_string());
        let value = T::Value::from("test_value".to_string());
        
        // Key should not exist initially
        assert!(!T::exists(&harness, &instance, &key).unwrap());
        assert_eq!(T::get(&harness, &instance, &key).unwrap(), None);
        
        // After putting, key should exist
        T::put(&mut harness, &mut instance, key.clone(), value).unwrap();
        assert!(T::exists(&harness, &instance, &key).unwrap());
        assert!(T::get(&harness, &instance, &key).unwrap().is_some());
        
        // After deleting, key should not exist
        T::delete(&mut harness, &mut instance, &key).unwrap();
        assert!(!T::exists(&harness, &instance, &key).unwrap());
        assert_eq!(T::get(&harness, &instance, &key).unwrap(), None);
    }

    // lexicon::tag("conformance.empty_values")
    #[test]
    fn test_empty_values<T>() 
    where 
        T: KvStorageConformance,
        T::Key: From<String> + std::fmt::Debug,
        T::Value: From<String> + std::fmt::Debug,
        T::Error: std::fmt::Debug,
    {
        let mut harness = T::create_instance();
        let mut instance = T::create_instance();
        
        let key = T::Key::from("empty_value_key".to_string());
        let empty_value = T::Value::from("".to_string());
        
        // Should be able to store empty values
        T::put(&mut harness, &mut instance, key.clone(), empty_value.clone()).unwrap();
        assert_eq!(T::get(&harness, &instance, &key).unwrap(), Some(empty_value));
        assert!(T::exists(&harness, &instance, &key).unwrap());
        assert_eq!(T::size(&harness, &instance).unwrap(), 1);
    }
}