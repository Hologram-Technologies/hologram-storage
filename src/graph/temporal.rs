use std::fmt;

use serde::{Deserialize, Serialize};

use crate::storage::content::ContentHash;

/// Monotonic timestamp in nanoseconds from Unix epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Timestamp(u64);

impl Timestamp {
    pub fn new(nanos: u64) -> Self {
        Self(nanos)
    }

    pub fn as_nanos(&self) -> u64 {
        self.0
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}ns", self.0)
    }
}

/// An individual operation within a commit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CommitOperation {
    CreateEntity {
        entity_id_hash: Vec<u8>,
        snapshot_hash: Vec<u8>,
    },
    UpdateEntity {
        entity_id_hash: Vec<u8>,
        old_hash: Vec<u8>,
        new_hash: Vec<u8>,
    },
    DeleteEntity {
        entity_id_hash: Vec<u8>,
        last_hash: Vec<u8>,
    },
    CreateRelationship {
        relationship_id_hash: Vec<u8>,
        snapshot_hash: Vec<u8>,
    },
    UpdateRelationship {
        relationship_id_hash: Vec<u8>,
        old_hash: Vec<u8>,
        new_hash: Vec<u8>,
    },
    DeleteRelationship {
        relationship_id_hash: Vec<u8>,
        last_hash: Vec<u8>,
    },
}

/// A commit represents a single atomic graph mutation.
/// Content-addressed and stored in CAS.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitData {
    pub parent_commit: Option<Vec<u8>>,
    pub timestamp: u64,
    pub author: String,
    pub message: String,
    pub operations: Vec<CommitOperation>,
}

/// A commit paired with its content hash, published to commit-log subscribers.
/// Carries the full `CommitData` (including per-operation records) so observers
/// can filter events — e.g. only relationship operations — without a CAS read.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitEvent {
    pub commit_hash: ContentHash,
    pub commit: CommitData,
}

/// Injectable clock trait for deterministic testing.
pub trait Clock: Send + Sync {
    fn now(&self) -> Timestamp;
}

/// Wall clock implementation using system time.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        Timestamp::new(nanos)
    }
}

/// Test clock with manually controlled time.
pub struct TestClock {
    current: std::sync::atomic::AtomicU64,
}

impl TestClock {
    pub fn new(start_nanos: u64) -> Self {
        Self {
            current: std::sync::atomic::AtomicU64::new(start_nanos),
        }
    }

    pub fn advance(&self, nanos: u64) {
        self.current
            .fetch_add(nanos, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Clock for TestClock {
    fn now(&self) -> Timestamp {
        let val = self
            .current
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Timestamp::new(val)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_ordering() {
        let t1 = Timestamp::new(100);
        let t2 = Timestamp::new(200);
        assert!(t1 < t2);
        assert_eq!(t1, Timestamp::new(100));
    }

    #[test]
    fn timestamp_display() {
        let t = Timestamp::new(1_000_000_000);
        assert_eq!(format!("{t}"), "1000000000ns");
    }

    #[test]
    fn system_clock_produces_nonzero() {
        let clock = SystemClock;
        let ts = clock.now();
        assert!(ts.as_nanos() > 0);
    }

    #[test]
    fn test_clock_is_monotonic() {
        let clock = TestClock::new(1000);
        let t1 = clock.now();
        let t2 = clock.now();
        let t3 = clock.now();
        assert!(t1 < t2);
        assert!(t2 < t3);
    }

    #[test]
    fn test_clock_advance() {
        let clock = TestClock::new(0);
        let t1 = clock.now();
        clock.advance(1000);
        let t2 = clock.now();
        assert!(t2.as_nanos() - t1.as_nanos() > 1000);
    }

    #[test]
    fn commit_operation_serialization() {
        let op = CommitOperation::CreateEntity {
            entity_id_hash: vec![1, 2, 3],
            snapshot_hash: vec![4, 5, 6],
        };
        let json = serde_json::to_string(&op).unwrap();
        assert!(!json.is_empty());
        let _: CommitOperation = serde_json::from_str(&json).unwrap();
    }

    #[test]
    fn commit_data_roundtrip() {
        let data = CommitData {
            parent_commit: None,
            timestamp: 12345,
            author: "test".into(),
            message: "initial".into(),
            operations: vec![CommitOperation::CreateEntity {
                entity_id_hash: vec![0; 32],
                snapshot_hash: vec![1; 32],
            }],
        };
        let json = serde_json::to_vec(&data).unwrap();
        let restored: CommitData = serde_json::from_slice(&json).unwrap();
        assert_eq!(restored.author, "test");
        assert_eq!(restored.operations.len(), 1);
    }
}
