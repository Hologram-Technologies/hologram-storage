/// Categories for classifying storage errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorCategory {
    Recoverable,
    Unrecoverable,
    Transient,
    Configuration,
    Network,
    Storage,
}

/// Unified error type for all hologram-storage operations.
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("key not found: {key}")]
    NotFound { key: String },

    #[error("key already exists: {key}")]
    AlreadyExists { key: String },

    #[error("serialization failed: {detail}")]
    SerializationFailed { detail: String },

    #[error("deserialization failed: {detail}")]
    DeserializationFailed { detail: String },

    #[error("compression failed: {detail}")]
    CompressionFailed { detail: String },

    #[error("decompression failed: {detail}")]
    DecompressionFailed { detail: String },

    #[error("context violation: {detail}")]
    ContextViolation { detail: String },

    #[error("invalid input: {detail}")]
    InvalidInput { detail: String },

    #[error("internal storage error: {detail}")]
    InternalError { detail: String },

    #[error("entity not found: {id}")]
    EntityNotFound { id: String },

    #[error("relationship not found: {id}")]
    RelationshipNotFound { id: String },

    #[error("dangling reference: relationship references non-existent entity {entity_id}")]
    DanglingReference { entity_id: String },

    #[error("version not found: entity {entity_id} version {version}")]
    VersionNotFound { entity_id: String, version: u64 },

    #[error("graph constraint violation: {detail}")]
    GraphConstraintViolation { detail: String },
}

impl StorageError {
    /// Returns the category of this error.
    pub fn category(&self) -> ErrorCategory {
        match self {
            StorageError::NotFound { .. } => ErrorCategory::Recoverable,
            StorageError::AlreadyExists { .. } => ErrorCategory::Recoverable,
            StorageError::SerializationFailed { .. } => ErrorCategory::Storage,
            StorageError::DeserializationFailed { .. } => ErrorCategory::Storage,
            StorageError::CompressionFailed { .. } => ErrorCategory::Storage,
            StorageError::DecompressionFailed { .. } => ErrorCategory::Storage,
            StorageError::ContextViolation { .. } => ErrorCategory::Unrecoverable,
            StorageError::InvalidInput { .. } => ErrorCategory::Recoverable,
            StorageError::InternalError { .. } => ErrorCategory::Unrecoverable,
            StorageError::EntityNotFound { .. } => ErrorCategory::Recoverable,
            StorageError::RelationshipNotFound { .. } => ErrorCategory::Recoverable,
            StorageError::DanglingReference { .. } => ErrorCategory::Unrecoverable,
            StorageError::VersionNotFound { .. } => ErrorCategory::Recoverable,
            StorageError::GraphConstraintViolation { .. } => ErrorCategory::Unrecoverable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_display_is_descriptive() {
        let err = StorageError::NotFound {
            key: "test_key".into(),
        };
        let display = format!("{err}");
        assert!(!display.is_empty());
        assert!(display.contains("test_key"));
    }

    #[test]
    fn error_debug_is_nonempty() {
        let err = StorageError::InternalError {
            detail: "something broke".into(),
        };
        let debug = format!("{err:?}");
        assert!(!debug.is_empty());
    }

    #[test]
    fn error_is_send_sync() {
        fn assert_send<T: Send>() {}
        fn assert_sync<T: Sync>() {}
        assert_send::<StorageError>();
        assert_sync::<StorageError>();
    }

    #[test]
    fn error_category_mapping() {
        assert_eq!(
            StorageError::NotFound { key: "k".into() }.category(),
            ErrorCategory::Recoverable
        );
        assert_eq!(
            StorageError::InternalError { detail: "x".into() }.category(),
            ErrorCategory::Unrecoverable
        );
        assert_eq!(
            StorageError::CompressionFailed { detail: "x".into() }.category(),
            ErrorCategory::Storage
        );
    }

    #[test]
    fn error_source_chain_is_shallow() {
        use std::error::Error;
        let err = StorageError::NotFound { key: "k".into() };
        let mut current = err.source();
        let mut depth = 0;
        while let Some(source) = current {
            depth += 1;
            current = source.source();
        }
        assert!(depth < 10);
    }
}
