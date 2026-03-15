use std::collections::HashMap;
use std::hash::Hash;

use crate::error::StorageError;

/// Metadata context associated with a stored value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    metadata: HashMap<String, String>,
}

impl Default for Context {
    fn default() -> Self {
        Self::new()
    }
}

impl Context {
    pub fn new() -> Self {
        Self {
            metadata: HashMap::new(),
        }
    }

    pub fn with_metadata(metadata: HashMap<String, String>) -> Self {
        Self { metadata }
    }

    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.metadata.insert(key.into(), value.into());
    }

    pub fn get_meta(&self, key: &str) -> Option<&str> {
        self.metadata.get(key).map(|s| s.as_str())
    }

    pub fn remove(&mut self, key: &str) -> Option<String> {
        self.metadata.remove(key)
    }

    pub fn metadata(&self) -> &HashMap<String, String> {
        &self.metadata
    }
}

/// Entry storing a value alongside its context.
#[derive(Debug, Clone)]
struct ContextEntry<V> {
    value: V,
    context: Context,
}

/// Context-aware key-value storage.
///
/// Each key has an isolated context. Storing a value with a context
/// preserves that context for later retrieval. Contexts do not leak
/// between keys.
#[derive(Debug)]
pub struct ContextDatabase<K: Eq + Hash, V> {
    data: HashMap<K, ContextEntry<V>>,
}

impl<K: Eq + Hash, V> Default for ContextDatabase<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Eq + Hash, V> ContextDatabase<K, V> {
    pub fn new() -> Self {
        Self {
            data: HashMap::new(),
        }
    }

    /// Store a value with associated context.
    pub fn put(&mut self, key: K, value: V, context: Context) -> Result<(), StorageError> {
        self.data.insert(key, ContextEntry { value, context });
        Ok(())
    }

    /// Retrieve a value and its associated context.
    pub fn get(&self, key: &K) -> Result<Option<(&V, &Context)>, StorageError> {
        Ok(self.data.get(key).map(|e| (&e.value, &e.context)))
    }

    /// Remove a key, returning the value and context if it existed.
    pub fn remove(&mut self, key: &K) -> Result<Option<(V, Context)>, StorageError> {
        Ok(self.data.remove(key).map(|e| (e.value, e.context)))
    }

    /// Check if a key exists.
    pub fn exists(&self, key: &K) -> Result<bool, StorageError> {
        Ok(self.data.contains_key(key))
    }

    /// Clear all entries.
    pub fn clear(&mut self) -> Result<(), StorageError> {
        self.data.clear();
        Ok(())
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// Whether the database is empty.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_and_retrieve_with_context() {
        let mut db: ContextDatabase<String, String> = ContextDatabase::new();
        let mut ctx = Context::new();
        ctx.set("author", "test");
        ctx.set("version", "1");

        db.put("key".into(), "value".into(), ctx.clone()).unwrap();

        let (value, retrieved_ctx) = db.get(&"key".into()).unwrap().unwrap();
        assert_eq!(value, "value");
        assert_eq!(retrieved_ctx, &ctx);
        assert_eq!(retrieved_ctx.get_meta("author"), Some("test"));
        assert_eq!(retrieved_ctx.get_meta("version"), Some("1"));
    }

    #[test]
    fn context_isolation_between_keys() {
        let mut db: ContextDatabase<String, String> = ContextDatabase::new();

        let mut ctx1 = Context::new();
        ctx1.set("scope", "key1");
        let mut ctx2 = Context::new();
        ctx2.set("scope", "key2");

        db.put("k1".into(), "v1".into(), ctx1.clone()).unwrap();
        db.put("k2".into(), "v2".into(), ctx2.clone()).unwrap();

        let (_, c1) = db.get(&"k1".into()).unwrap().unwrap();
        let (_, c2) = db.get(&"k2".into()).unwrap().unwrap();
        assert_eq!(c1.get_meta("scope"), Some("key1"));
        assert_eq!(c2.get_meta("scope"), Some("key2"));
        assert_ne!(c1, c2);
    }

    #[test]
    fn context_not_cross_contaminated() {
        let mut db: ContextDatabase<String, String> = ContextDatabase::new();

        let mut ctx = Context::new();
        ctx.set("secret", "hidden");
        db.put("k1".into(), "v1".into(), ctx).unwrap();
        db.put("k2".into(), "v2".into(), Context::new()).unwrap();

        let (_, c2) = db.get(&"k2".into()).unwrap().unwrap();
        assert_eq!(c2.get_meta("secret"), None);
    }

    #[test]
    fn context_restored_on_retrieval() {
        let mut db: ContextDatabase<String, Vec<u8>> = ContextDatabase::new();
        let mut ctx = Context::new();
        ctx.set("format", "binary");
        ctx.set("encoding", "utf8");

        db.put("data".into(), vec![1, 2, 3], ctx.clone()).unwrap();

        let (val, restored_ctx) = db.get(&"data".into()).unwrap().unwrap();
        assert_eq!(val, &vec![1, 2, 3]);
        assert_eq!(restored_ctx.get_meta("format"), Some("binary"));
        assert_eq!(restored_ctx.get_meta("encoding"), Some("utf8"));
    }

    #[test]
    fn remove_returns_context() {
        let mut db: ContextDatabase<String, String> = ContextDatabase::new();
        let mut ctx = Context::new();
        ctx.set("tag", "removable");
        db.put("k".into(), "v".into(), ctx).unwrap();

        let (val, removed_ctx) = db.remove(&"k".into()).unwrap().unwrap();
        assert_eq!(val, "v");
        assert_eq!(removed_ctx.get_meta("tag"), Some("removable"));
        assert!(db.get(&"k".into()).unwrap().is_none());
    }

    #[test]
    fn overwrite_replaces_context() {
        let mut db: ContextDatabase<String, String> = ContextDatabase::new();
        let mut ctx1 = Context::new();
        ctx1.set("version", "1");
        let mut ctx2 = Context::new();
        ctx2.set("version", "2");

        db.put("k".into(), "v1".into(), ctx1).unwrap();
        db.put("k".into(), "v2".into(), ctx2).unwrap();

        let (val, ctx) = db.get(&"k".into()).unwrap().unwrap();
        assert_eq!(val, "v2");
        assert_eq!(ctx.get_meta("version"), Some("2"));
    }

    #[test]
    fn empty_context() {
        let mut db: ContextDatabase<String, String> = ContextDatabase::new();
        db.put("k".into(), "v".into(), Context::new()).unwrap();
        let (_, ctx) = db.get(&"k".into()).unwrap().unwrap();
        assert!(ctx.metadata().is_empty());
    }

    #[test]
    fn clear_and_len() {
        let mut db: ContextDatabase<String, String> = ContextDatabase::new();
        assert!(db.is_empty());
        assert_eq!(db.len(), 0);

        db.put("k1".into(), "v1".into(), Context::new()).unwrap();
        db.put("k2".into(), "v2".into(), Context::new()).unwrap();
        assert_eq!(db.len(), 2);
        assert!(!db.is_empty());

        db.clear().unwrap();
        assert!(db.is_empty());
        assert_eq!(db.len(), 0);
    }
}
