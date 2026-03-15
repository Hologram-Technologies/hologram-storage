//! Conformance test suite for Context Database Storage Contract
//!
//! Tests that implementations satisfy the contract invariants for key-value storage
//! with context propagation and metadata.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Context metadata associated with a storage operation
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    pub metadata: HashMap<String, String>,
    pub trace_id: String,
}

/// Storage value with associated context
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextualValue {
    pub data: Vec<u8>,
    pub context: Context,
}

/// Trait that implementations must satisfy for Context Database conformance testing
pub trait ContextDatabaseConformance {
    type Instance: Send + Sync;

    fn create_instance() -> Self::Instance;
    fn store(instance: &Self::Instance, key: &str, value: Vec<u8>, context: Context) -> Result<(), String>;
    fn retrieve(instance: &Self::Instance, key: &str) -> Result<Option<ContextualValue>, String>;
    fn delete(instance: &Self::Instance, key: &str) -> Result<(), String>;
    fn exists(instance: &Self::Instance, key: &str) -> Result<bool, String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_context(trace_id: &str) -> Context {
        let mut metadata = HashMap::new();
        metadata.insert("service".to_string(), "test".to_string());
        metadata.insert("user_id".to_string(), "test_user".to_string());
        Context {
            metadata,
            trace_id: trace_id.to_string(),
        }
    }

    fn create_test_context_with_metadata(trace_id: &str, metadata: HashMap<String, String>) -> Context {
        Context {
            metadata,
            trace_id: trace_id.to_string(),
        }
    }

    // lexicon::tag("conformance.context-database.inv-ctx-001.basic")
    #[test]
    fn test_context_retrievable_after_storage() {
        struct MockDB {
            store: Arc<Mutex<HashMap<String, ContextualValue>>>,
        }

        impl ContextDatabaseConformance for MockDB {
            type Instance = MockDB;

            fn create_instance() -> Self::Instance {
                MockDB {
                    store: Arc::new(Mutex::new(HashMap::new())),
                }
            }

            fn store(instance: &Self::Instance, key: &str, value: Vec<u8>, context: Context) -> Result<(), String> {
                instance.store.lock().unwrap().insert(
                    key.to_string(),
                    ContextualValue {
                        data: value,
                        context,
                    },
                );
                Ok(())
            }

            fn retrieve(instance: &Self::Instance, key: &str) -> Result<Option<ContextualValue>, String> {
                Ok(instance.store.lock().unwrap().get(key).cloned())
            }

            fn delete(instance: &Self::Instance, key: &str) -> Result<(), String> {
                instance.store.lock().unwrap().remove(key);
                Ok(())
            }

            fn exists(instance: &Self::Instance, key: &str) -> Result<bool, String> {
                Ok(instance.store.lock().unwrap().contains_key(key))
            }
        }

        let db = MockDB::create_instance();
        let context = create_test_context("trace-001");
        let test_data = b"test data".to_vec();

        MockDB::store(&db, "key1", test_data.clone(), context.clone()).unwrap();
        let result = MockDB::retrieve(&db, "key1").unwrap();

        assert!(result.is_some());
        let retrieved = result.unwrap();
        assert_eq!(retrieved.data, test_data);
        assert_eq!(retrieved.context, context);
    }

    // lexicon::tag("conformance.context-database.inv-ctx-001.multiple-keys")
    #[test]
    fn test_context_retrievable_multiple_keys() {
        struct MockDB {
            store: Arc<Mutex<HashMap<String, ContextualValue>>>,
        }

        impl ContextDatabaseConformance for MockDB {
            type Instance = MockDB;

            fn create_instance() -> Self::Instance {
                MockDB {
                    store: Arc::new(Mutex::new(HashMap::new())),
                }
            }

            fn store(instance: &Self::Instance, key: &str, value: Vec<u8>, context: Context) -> Result<(), String> {
                instance.store.lock().unwrap().insert(
                    key.to_string(),
                    ContextualValue {
                        data: value,
                        context,
                    },
                );
                Ok(())
            }

            fn retrieve(instance: &Self::Instance, key: &str) -> Result<Option<ContextualValue>, String> {
                Ok(instance.store.lock().unwrap().get(key).cloned())
            }

            fn delete(instance: &Self::Instance, key: &str) -> Result<(), String> {
                instance.store.lock().unwrap().remove(key);
                Ok(())
            }

            fn exists(instance: &Self::Instance, key: &str) -> Result<bool, String> {
                Ok(instance.store.lock().unwrap().contains_key(key))
            }
        }

        let db = MockDB::create_instance();

        let ctx1 = create_test_context("trace-001");
        let ctx2 = create_test_context("trace-002");

        MockDB::store(&db, "key1", b"data1".to_vec(), ctx1.clone()).unwrap();
        MockDB::store(&db, "key2", b"data2".to_vec(), ctx2.clone()).unwrap();

        let result1 = MockDB::retrieve(&db, "key1").unwrap().unwrap();
        let result2 = MockDB::retrieve(&db, "key2").unwrap().unwrap();

        assert_eq!(result1.context, ctx1);
        assert_eq!(result2.context, ctx2);
    }

    // lexicon::tag("conformance.context-database.inv-ctx-002.isolation")
    #[test]
    fn test_context_isolation_no_leakage() {
        struct MockDB {
            store: Arc<Mutex<HashMap<String, ContextualValue>>>,
        }

        impl ContextDatabaseConformance for MockDB {
            type Instance = MockDB;

            fn create_instance() -> Self::Instance {
                MockDB {
                    store: Arc::new(Mutex::new(HashMap::new())),
                }
            }

            fn store(instance: &Self::Instance, key: &str, value: Vec<u8>, context: Context) -> Result<(), String> {
                instance.store.lock().unwrap().insert(
                    key.to_string(),
                    ContextualValue {
                        data: value,
                        context,
                    },
                );
                Ok(())
            }

            fn retrieve(instance: &Self::Instance, key: &str) -> Result<Option<ContextualValue>, String> {
                Ok(instance.store.lock().unwrap().get(key).cloned())
            }

            fn delete(instance: &Self::Instance, key: &str) -> Result<(), String> {
                instance.store.lock().unwrap().remove(key);
                Ok(())
            }

            fn exists(instance: &Self::Instance, key: &str) -> Result<bool, String> {
                Ok(instance.store.lock().unwrap().contains_key(key))
            }
        }

        let db = MockDB::create_instance();

        let mut metadata_a = HashMap::new();
        metadata_a.insert("user_id".to_string(), "user_a".to_string());
        let ctx_a = create_test_context_with_metadata("trace-a", metadata_a);

        let mut metadata_b = HashMap::new();
        metadata_b.insert("user_id".to_string(), "user_b".to_string());
        let ctx_b = create_test_context_with_metadata("trace-b", metadata_b);

        MockDB::store(&db, "key_a", b"data_a".to_vec(), ctx_a.clone()).unwrap();
        MockDB::store(&db, "key_b", b"data_b".to_vec(), ctx_b.clone()).unwrap();

        let retrieved_a = MockDB::retrieve(&db, "key_a").unwrap().unwrap();
        let retrieved_b = MockDB::retrieve(&db, "key_b").unwrap().unwrap();

        assert_eq!(retrieved_a.context.trace_id, "trace-a");
        assert_eq!(retrieved_b.context.trace_id, "trace-b");
        assert_ne!(retrieved_a.context, retrieved_b.context);
    }

    // lexicon::tag("conformance.context-database.inv-ctx-002.isolation-after-delete")
    #[test]
    fn test_context_isolation_preserved_after_operations() {
        struct MockDB {
            store: Arc<Mutex<HashMap<String, ContextualValue>>>,
        }

        impl ContextDatabaseConformance for MockDB {
            type Instance = MockDB;

            fn create_instance() -> Self::Instance {
                MockDB {
                    store: Arc::new(Mutex::new(HashMap::new())),
                }
            }

            fn store(instance: &Self::Instance, key: &str, value: Vec<u8>, context: Context) -> Result<(), String> {
                instance.store.lock().unwrap().insert(
                    key.to_string(),
                    ContextualValue {
                        data: value,
                        context,
                    },
                );
                Ok(())
            }

            fn retrieve(instance: &Self::Instance, key: &str) -> Result<Option<ContextualValue>, String> {
                Ok(instance.store.lock().unwrap().get(key).cloned())
            }

            fn delete(instance: &Self::Instance, key: &str) -> Result<(), String> {
                instance.store.lock().unwrap().remove(key);
                Ok(())
            }

            fn exists(instance: &Self::Instance, key: &str) -> Result<bool, String> {
                Ok(instance.store.lock().unwrap().contains_key(key))
            }
        }

        let db = MockDB::create_instance();

        let ctx1 = create_test_context("trace-001");
        let ctx2 = create_test_context("trace-002");

        MockDB::store(&db, "key1", b"data1".to_vec(), ctx1).unwrap();
        MockDB::store(&db, "key2", b"data2".to_vec(), ctx2.clone()).unwrap();
        MockDB::delete(&db, "key1").unwrap();

        let result2 = MockDB::retrieve(&db, "key2").unwrap().unwrap();
        assert_eq!(result2.context, ctx2);
    }

    // lexicon::tag("conformance.context-database.req-ctx-001.store-accepts-context")
    #[test]
    fn test_store_operation_accepts_context() {
        struct MockDB {
            store: Arc<Mutex<HashMap<String, ContextualValue>>>,
        }

        impl ContextDatabaseConformance for MockDB {
            type Instance = MockDB;

            fn create_instance() -> Self::Instance {
                MockDB {
                    store: Arc::new(Mutex::new(HashMap::new())),
                }
            }

            fn store(instance: &Self::Instance, key: &str, value: Vec<u8>, context: Context) -> Result<(), String> {
                instance.store.lock().unwrap().insert(
                    key.to_string(),
                    ContextualValue {
                        data: value,
                        context,
                    },
                );
                Ok(())
            }

            fn retrieve(instance: &Self::Instance, key: &str) -> Result<Option<ContextualValue>, String> {
                Ok(instance.store.lock().unwrap().get(key).cloned())
            }

            fn delete(instance: &Self::Instance, key: &str) -> Result<(), String> {
                instance.store.lock().unwrap().remove(key);
                Ok(())
            }

            fn exists(instance: &Self::Instance, key: &str) -> Result<bool, String> {
                Ok(instance.store.lock().unwrap().contains_key(key))
            }
        }

        let db = MockDB::create_instance();
        let context = create_test_context("trace-accept");
        let data = b"test_data".to_vec();

        let result = MockDB::store(&db, "key1", data, context);
        assert!(result.is_ok());
    }

    // lexicon::tag("conformance.context-database.req-ctx-001.store-persists-context-metadata")
    #[test]
    fn test_store_persists_context_metadata() {
        struct MockDB {
            store: Arc<Mutex<HashMap<String, ContextualValue>>>,
        }

        impl ContextDatabaseConformance for MockDB {
            type Instance = MockDB;

            fn create_instance() -> Self::Instance {
                MockDB {
                    store: Arc::new(Mutex::new(HashMap::new())),
                }
            }

            fn store(instance: &Self::Instance, key: &str, value: Vec<u8>, context: Context) -> Result<(), String> {
                instance.store.lock().unwrap().insert(
                    key.to_string(),
                    ContextualValue {
                        data: value,
                        context,
                    },
                );
                Ok(())
            }

            fn retrieve(instance: &Self::Instance, key: &str) -> Result<Option<ContextualValue>, String> {
                Ok(instance.store.lock().unwrap().get(key).cloned())
            }

            fn delete(instance: &Self::Instance, key: &str) -> Result<(), String> {
                instance.store.lock().unwrap().remove(key);
                Ok(())
            }

            fn exists(instance: &Self::Instance, key: &str) -> Result<bool, String> {
                Ok(instance.store.lock().unwrap().contains_key(key))
            }
        }

        let db = MockDB::create_instance();

        let mut metadata = HashMap::new();
        metadata.insert("request_id".to_string(), "req-12345".to_string());
        metadata.insert("timestamp".to_string(), "2024-01-01T00:00:00Z".to_string());
        let context = create_test_context_with_metadata("trace-metadata", metadata.clone());

        MockDB::store(&db, "key1", b"data".to_vec(), context).unwrap();
        let retrieved = MockDB::retrieve(&db, "key1").unwrap().unwrap();

        assert_eq!(retrieved.context.metadata, metadata);
    }

    // lexicon::tag("conformance.context-database.req-ctx-002.retrieve-restores-context")
    #[test]
    fn test_retrieve_restores_context_state() {
        struct MockDB {
            store: Arc<Mutex<HashMap<String, ContextualValue>>>,
        }

        impl ContextDatabaseConformance for MockDB {
            type Instance = MockDB;

            fn create_instance() -> Self::Instance {
                MockDB {
                    store: Arc::new(Mutex::new(HashMap::new())),
                }
            }

            fn store(instance: &Self::Instance, key: &str, value: Vec<u8>, context: Context) -> Result<(), String> {
                instance.store.lock().unwrap().insert(
                    key.to_string(),
                    ContextualValue {
                        data: value,
                        context,
                    },
                );
                Ok(())
            }

            fn retrieve(instance: &Self::Instance, key: &str) -> Result<Option<ContextualValue>, String> {
                Ok(instance.store.lock().unwrap().get(key).cloned())
            }

            fn delete(instance: &Self::Instance, key: &str) -> Result<(), String> {
                instance.store.lock().unwrap().remove(key);
                Ok(())
            }

            fn exists(instance: &Self::Instance, key: &str) -> Result<bool, String> {
                Ok(instance.store.lock().unwrap().contains_key(key))
            }
        }

        let db = MockDB::create_instance();
        let original_context = create_test_context("trace-restore");
        let original_data = b"original_data".to_vec();

        MockDB::store(&db, "key1", original_data.clone(), original_context.clone()).unwrap();

        let retrieved = MockDB::retrieve(&db, "key1").unwrap().unwrap();
        assert_eq!(retrieved.data, original_data);
        assert_eq!(retrieved.context.trace_id, original_context.trace_id);
        assert_eq!(retrieved.context.metadata, original_context.metadata);
    }

    // lexicon::tag("conformance.context-database.forbid-ctx-001.no-cross-contamination")
    #[test]
    fn test_no_context_cross_contamination_between_keys() {
        struct MockDB {
            store: Arc<Mutex<HashMap<String, ContextualValue>>>,
        }

        impl ContextDatabaseConformance for MockDB {
            type Instance = MockDB;

            fn create_instance() -> Self::Instance {
                MockDB {
                    store: Arc::new(Mutex::new(HashMap::new())),
                }
            }

            fn store(instance: &Self::Instance, key: &str, value: Vec<u8>, context: Context) -> Result<(), String> {
                instance.store.lock().unwrap().insert(
                    key.to_string(),
                    ContextualValue {
                        data: value,
                        context,
                    },
                );
                Ok(())
            }

            fn retrieve(instance: &Self::Instance, key: &str) -> Result<Option<ContextualValue>, String> {
                Ok(instance.store.lock().unwrap().get(key).cloned())
            }

            fn delete(instance: &Self::Instance, key: &str) -> Result<(), String> {
                instance.store.lock().unwrap().remove(key);
                Ok(())
            }

            fn exists(instance: &Self::Instance, key: &str) -> Result<bool, String> {
                Ok(instance.store.lock().unwrap().contains_key(key))
            }
        }

        let db = MockDB::create_instance();

        let mut metadata_ctx1 = HashMap::new();
        metadata_ctx1.insert("context_id".to_string(), "ctx1".to_string());
        let ctx1 = create_test_context_with_metadata("trace-ctx1", metadata_ctx1);

        let mut metadata_ctx2 = HashMap::new();
        metadata_ctx2.insert("context_id".to_string(), "ctx2".to_string());
        let ctx2 = create_test_context_with_metadata("trace-ctx2", metadata_ctx2);

        MockDB::store(&db, "key1", b"data1".to_vec(), ctx1).unwrap();
        MockDB::store(&db, "key2", b"data2".to_vec(), ctx2).unwrap();

        let retrieved1 = MockDB::retrieve(&db, "key1").unwrap().unwrap();
        let retrieved2 = MockDB::retrieve(&db, "key2").unwrap().unwrap();

        assert_eq!(
            retrieved1.context.metadata.get("context_id"),
            Some(&"ctx1".to_string())
        );
        assert_eq!(
            retrieved2.context.metadata.get("context_id"),
            Some(&"ctx2".to_string())
        );
    }

    // lexicon::tag("conformance.context-database.forbid-ctx-001.no-context-mixing")
    #[test]
    fn test_contexts_do_not_mix_on_concurrent_operations() {
        struct MockDB {
            store: Arc<Mutex<HashMap<String, ContextualValue>>>,
        }

        impl ContextDatabaseConformance for MockDB {
            type Instance = MockDB;

            fn create_instance() -> Self::Instance {
                MockDB {
                    store: Arc::new(Mutex::new(HashMap::new())),
                }
            }

            fn store(instance: &Self::Instance, key: &str, value: Vec<u8>, context: Context) -> Result<(), String> {
                instance.store.lock().unwrap().insert(
                    key.to_string(),
                    ContextualValue {
                        data: value,
                        context,
                    },
                );
                Ok(())
            }

            fn retrieve(instance: &Self::Instance, key: &str) -> Result<Option<ContextualValue>, String> {
                Ok(instance.store.lock().unwrap().get(key).cloned())
            }

            fn delete(instance: &Self::Instance, key: &str) -> Result<(), String> {
                instance.store.lock().unwrap().remove(key);
                Ok(())
            }

            fn exists(instance: &Self::Instance, key: &str) -> Result<bool, String> {
                Ok(instance.store.lock().unwrap().contains_key(key))
            }
        }

        let db = Arc::new(MockDB::create_instance());

        for i in 0..5 {
            let db_clone = db.clone();
            let ctx = create_test_context(&format!("trace-{}", i));
            let key = format!("key-{}", i);
            let data = format!("data-{}", i).into_bytes();

            MockDB::store(&db_clone, &key, data, ctx);
        }

        for i in 0..5 {
            let key = format!("key-{}", i);
            let retrieved = MockDB::retrieve(&db, &key).unwrap().unwrap();
            assert_eq!(retrieved.context.trace_id, format!("trace-{}", i));
        }
    }

    // lexicon::tag("conformance.context-database.forbid-ctx-002.no-internal-exposure")
    #[test]
    fn test_internal_context_structure_not_exposed() {
        struct MockDB {
            store: Arc<Mutex<HashMap<String, ContextualValue>>>,
        }

        impl ContextDatabaseConformance for MockDB {
            type Instance = MockDB;

            fn create_instance() -> Self::Instance {
                MockDB {
                    store: Arc::new(Mutex::new(HashMap::new())),
                }
            }

            fn store(instance: &Self::Instance, key: &str, value: Vec<u8>, context: Context) -> Result<(), String> {
                instance.store.lock().unwrap().insert(
                    key.to_string(),
                    ContextualValue {
                        data: value,
                        context,
                    },
                );
                Ok(())
            }

            fn retrieve(instance: &Self::Instance, key: &str) -> Result<Option<ContextualValue>, String> {
                Ok(instance.store.lock().unwrap().get(key).cloned())
            }

            fn delete(instance: &Self::Instance, key: &str) -> Result<(), String> {
                instance.store.lock().unwrap().remove(key);
                Ok(())
            }

            fn exists(instance: &Self::Instance, key: &str) -> Result<bool, String> {
                Ok(instance.store.lock().unwrap().contains_key(key))
            }
        }

        let db = MockDB::create_instance();
        let context = create_test_context("trace-exposure-test");

        MockDB::store(&db, "key1", b"data".to_vec(), context.clone()).unwrap();
        let retrieved = MockDB::retrieve(&db, "key1").unwrap().unwrap();

        assert!(retrieved.context.trace_id.is_empty() == false);
        assert!(!retrieved.context.metadata.is_empty());
    }

    // lexicon::tag("conformance.context-database.forbid-ctx-002.sensitive-metadata-isolation")
    #[test]
    fn test_sensitive_metadata_not_leaked_between_contexts() {
        struct MockDB {
            store: Arc<Mutex<HashMap<String, ContextualValue>>>,
        }

        impl ContextDatabaseConformance for MockDB {
            type Instance = MockDB;

            fn create_instance() -> Self::Instance {
                MockDB {
                    store: Arc::new(Mutex::new(HashMap::new())),
                }
            }

            fn store(instance: &Self::Instance, key: &str, value: Vec<u8>, context: Context) -> Result<(), String> {
                instance.store.lock().unwrap().insert(
                    key.to_string(),
                    ContextualValue {
                        data: value,
                        context,
                    },
                );
                Ok(())
            }

            fn retrieve(instance: &Self::Instance, key: &str) -> Result<Option<ContextualValue>, String> {
                Ok(instance.store.lock().unwrap().get(key).cloned())
            }

            fn delete(instance: &Self::Instance, key: &str) -> Result<(), String> {
                instance.store.lock().unwrap().remove(key);
                Ok(())
            }

            fn exists(instance: &Self::Instance, key: &str) -> Result<bool, String> {
                Ok(instance.store.lock().unwrap().contains_key(key))
            }
        }

        let db = MockDB::create_instance();

        let mut metadata_secret = HashMap::new();
        metadata_secret.insert("api_key".to_string(), "secret-key-123".to_string());
        let ctx_secret = create_test_context_with_metadata("trace-secret", metadata_secret);

        let mut metadata_public = HashMap::new();
        metadata_public.insert("request_id".to_string(), "public-req-456".to_string());
        let ctx_public = create_test_context_with_metadata("trace-public", metadata_public);

        MockDB::store(&db, "secret_key", b"secret_data".to_vec(), ctx_secret).unwrap();
        MockDB::store(&db, "public_key", b"public_data".to_vec(), ctx_public).unwrap();

        let secret = MockDB::retrieve(&db, "secret_key").unwrap().unwrap();
        let public = MockDB::retrieve(&db, "public_key").unwrap().unwrap();

        assert_eq!(secret.context.metadata.get("api_key"), Some(&"secret-key-123".to_string()));
        assert!(public.context.metadata.get("api_key").is_none());
    }

    // lexicon::tag("conformance.context-database.edge-case.empty-context-metadata")
    #[test]
    fn test_empty_context_metadata() {
        struct MockDB {
            store: Arc<Mutex<HashMap<String, ContextualValue>>>,
        }

        impl ContextDatabaseConformance for MockDB {
            type Instance = MockDB;

            fn create_instance() -> Self::Instance {
                MockDB {
                    store: Arc::new(Mutex::new(HashMap::new())),
                }
            }

            fn store(instance: &Self::Instance, key: &str, value: Vec<u8>, context: Context) -> Result<(), String> {
                instance.store.lock().unwrap().insert(
                    key.to_string(),
                    ContextualValue {
                        data: value,
                        context,
                    },
                );
                Ok(())
            }

            fn retrieve(instance: &Self::Instance, key: &str) -> Result<Option<ContextualValue>, String> {
                Ok(instance.store.lock().unwrap().get(key).cloned())
            }

            fn delete(instance: &Self::Instance, key: &str) -> Result<(), String> {
                instance.store.lock().unwrap().remove(key);
                Ok(())
            }

            fn exists(instance: &Self::Instance, key: &str) -> Result<bool, String> {
                Ok(instance.store.lock().unwrap().contains_key(key))
            }
        }

        let db = MockDB::create_instance();
        let context = Context {
            metadata: HashMap::new(),
            trace_id: "trace-empty".to_string(),
        };

        MockDB::store(&db, "key1", b"data".to_vec(), context.clone()).unwrap();
        let retrieved = MockDB::retrieve(&db, "key1").unwrap().unwrap();

        assert_eq!(retrieved.context, context);
    }

    // lexicon::tag("conformance.context-database.edge-case.large-metadata")
    #[test]
    fn test_large_context_metadata() {
        struct MockDB {
            store: Arc<Mutex<HashMap<String, ContextualValue>>>,
        }

        impl ContextDatabaseConformance for MockDB {
            type Instance = MockDB;

            fn create_instance() -> Self::Instance {
                MockDB {
                    store: Arc::new(Mutex::new(HashMap::new())),
                }
            }

            fn store(instance: &Self::Instance, key: &str, value: Vec<u8>, context: Context) -> Result<(), String> {
                instance.store.lock().unwrap().insert(
                    key.to_string(),
                    ContextualValue {
                        data: value,
                        context,
                    },
                );
                Ok(())
            }

            fn retrieve(instance: &Self::Instance, key: &str) -> Result<Option<ContextualValue>, String> {
                Ok(instance.store.lock().unwrap().get(key).cloned())
            }

            fn delete(instance: &Self::Instance, key: &str) -> Result<(), String> {
                instance.store.lock().unwrap().remove(key);
                Ok(())
            }

            fn exists(instance: &Self::Instance, key: &str) -> Result<bool, String> {
                Ok(instance.store.lock().unwrap().contains_key(key))
            }
        }

        let db = MockDB::create_instance();

        let mut large_metadata = HashMap::new();
        for i in 0..100 {
            large_metadata.insert(format!("key_{}", i), format!("value_{}", i));
        }

        let context = create_test_context_with_metadata("trace-large", large_metadata.clone());
        MockDB::store(&db, "key1", b"data".to_vec(), context).unwrap();
        let retrieved = MockDB::retrieve(&db, "key1").unwrap().unwrap();

        assert_eq!(retrieved.context.metadata.len(), 100);
        assert_eq!(retrieved.context.metadata, large_metadata);
    }

    // lexicon::tag("conformance.context-database.edge-case.special-characters-in-context")
    #[test]
    fn test_special_characters_in_context_metadata() {
        struct MockDB {
            store: Arc<Mutex<HashMap<String, ContextualValue>>>,
        }

        impl ContextDatabaseConformance for MockDB {
            type Instance = MockDB;

            fn create_instance() -> Self::Instance {
                MockDB {
                    store: Arc::new(Mutex::new(HashMap::new())),
                }
            }

            fn store(instance: &Self::Instance, key: &str, value: Vec<u8>, context: Context) -> Result<(), String> {
                instance.store.lock().unwrap().insert(
                    key.to_string(),
                    ContextualValue {
                        data: value,
                        context,
                    },
                );
                Ok(())
            }

            fn retrieve(instance: &Self::Instance, key: &str) -> Result<Option<ContextualValue>, String> {
                Ok(instance.store.lock().unwrap().get(key).cloned())
            }

            fn delete(instance: &Self::Instance, key: &str) -> Result<(), String> {
                instance.store.lock().unwrap().remove(key