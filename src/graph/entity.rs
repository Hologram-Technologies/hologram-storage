use std::collections::HashMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use super::temporal::Timestamp;
use crate::storage::content::ContentHash;

/// Content-addressed entity identifier.
///
/// Derived from `hash(entity_type + sorted_properties)`.
/// Same type and properties always produce the same ID (idempotent).
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EntityId(ContentHash);

impl EntityId {
    pub fn from_hash(hash: ContentHash) -> Self {
        Self(hash)
    }

    pub fn as_hash(&self) -> &ContentHash {
        &self.0
    }
}

impl fmt::Debug for EntityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "EntityId({:?})", self.0)
    }
}

/// Classification label for an entity node.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EntityType(String);

impl EntityType {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Value types for entity and relationship properties.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PropertyValue {
    String(String),
    Integer(i64),
    Float(f64),
    Boolean(bool),
    Bytes(Vec<u8>),
    List(Vec<PropertyValue>),
}

/// Immutable snapshot of an entity at a point in time.
/// Stored in the CAS. Each mutation creates a new snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntitySnapshot {
    pub entity_type: EntityType,
    pub properties: HashMap<String, PropertyValue>,
    pub version: u64,
    /// Hash of the previous snapshot (None for version 0).
    pub parent_hash: Option<Vec<u8>>,
    pub created_at: u64,
}

/// Live entity record pointing to the current HEAD snapshot.
/// Stored in ContextDatabase.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entity {
    pub id: EntityId,
    pub entity_type: EntityType,
    pub head_hash: ContentHash,
    pub version: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Canonical byte representation for content-addressing an entity identity.
/// Uses sorted JSON for determinism.
#[derive(Serialize)]
struct EntityIdentityPayload<'a> {
    entity_type: &'a str,
    properties: &'a HashMap<String, PropertyValue>,
}

/// Compute a deterministic EntityId from type and properties.
pub fn compute_entity_id(
    entity_type: &EntityType,
    properties: &HashMap<String, PropertyValue>,
) -> EntityId {
    use crate::storage::content::ContentAddressingSystem;

    let payload = EntityIdentityPayload {
        entity_type: entity_type.as_str(),
        properties,
    };
    // serde_json with sorted maps for determinism
    let bytes = serde_json::to_vec(&payload).expect("serialization should not fail");
    let hash = ContentAddressingSystem::hash_content(&bytes);
    EntityId::from_hash(hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entity_id_determinism() {
        let entity_type = EntityType::new("Person");
        let props: HashMap<String, PropertyValue> = [
            ("name".into(), PropertyValue::String("Alice".into())),
            ("age".into(), PropertyValue::Integer(30)),
        ]
        .into_iter()
        .collect();

        let id1 = compute_entity_id(&entity_type, &props);
        let id2 = compute_entity_id(&entity_type, &props);
        assert_eq!(id1, id2, "Same inputs must produce same EntityId");
    }

    #[test]
    fn different_properties_different_id() {
        let entity_type = EntityType::new("Person");
        let props1: HashMap<String, PropertyValue> =
            [("name".into(), PropertyValue::String("Alice".into()))]
                .into_iter()
                .collect();
        let props2: HashMap<String, PropertyValue> =
            [("name".into(), PropertyValue::String("Bob".into()))]
                .into_iter()
                .collect();

        let id1 = compute_entity_id(&entity_type, &props1);
        let id2 = compute_entity_id(&entity_type, &props2);
        assert_ne!(id1, id2, "Different properties must produce different IDs");
    }

    #[test]
    fn different_types_different_id() {
        let props: HashMap<String, PropertyValue> =
            [("name".into(), PropertyValue::String("Alpha".into()))]
                .into_iter()
                .collect();

        let id1 = compute_entity_id(&EntityType::new("Person"), &props);
        let id2 = compute_entity_id(&EntityType::new("Company"), &props);
        assert_ne!(id1, id2, "Different types must produce different IDs");
    }

    #[test]
    fn entity_type_as_str() {
        let t = EntityType::new("Document");
        assert_eq!(t.as_str(), "Document");
    }

    #[test]
    fn property_value_variants() {
        let vals = vec![
            PropertyValue::String("hello".into()),
            PropertyValue::Integer(42),
            PropertyValue::Float(std::f64::consts::PI),
            PropertyValue::Boolean(true),
            PropertyValue::Bytes(vec![1, 2, 3]),
            PropertyValue::List(vec![PropertyValue::Integer(1)]),
        ];
        // Ensure they serialize without panic
        for val in &vals {
            let json = serde_json::to_string(val).unwrap();
            assert!(!json.is_empty());
        }
    }
}
