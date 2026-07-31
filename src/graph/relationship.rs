use std::collections::HashMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use super::entity::{EntityId, PropertyValue};
use super::temporal::Timestamp;
use crate::storage::content::ContentHash;

/// Content-addressed relationship identifier.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RelationshipId(ContentHash);

impl RelationshipId {
    pub fn from_hash(hash: ContentHash) -> Self {
        Self(hash)
    }

    pub fn as_hash(&self) -> &ContentHash {
        &self.0
    }
}

impl fmt::Debug for RelationshipId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RelationshipId({:?})", self.0)
    }
}

/// Semantic type label for a relationship edge.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RelationshipType(String);

impl RelationshipType {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Immutable snapshot of a relationship at a point in time.
/// Stored in the CAS.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelationshipSnapshot {
    pub relationship_type: RelationshipType,
    pub source_hash: Vec<u8>,
    pub target_hash: Vec<u8>,
    pub properties: HashMap<String, PropertyValue>,
    pub context_string: String,
    pub version: u64,
    pub parent_hash: Option<Vec<u8>>,
    pub created_at: u64,
}

/// Live relationship record pointing to the current HEAD snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Relationship {
    pub id: RelationshipId,
    pub relationship_type: RelationshipType,
    pub source: EntityId,
    pub target: EntityId,
    pub head_hash: ContentHash,
    pub version: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Canonical byte representation for content-addressing a relationship identity.
#[derive(Serialize)]
struct RelationshipIdentityPayload<'a> {
    relationship_type: &'a str,
    source_hash: &'a [u8],
    target_hash: &'a [u8],
    properties: &'a HashMap<String, PropertyValue>,
    context_string: &'a str,
    nonce: u64,
}

/// Compute a deterministic RelationshipId.
///
/// Includes a nonce to allow multiple relationships of the same type
/// between the same entities (multi-edge support).
pub fn compute_relationship_id(
    relationship_type: &RelationshipType,
    source: &EntityId,
    target: &EntityId,
    properties: &HashMap<String, PropertyValue>,
    context_string: &str,
    nonce: u64,
) -> RelationshipId {
    use crate::storage::content::ContentAddressingSystem;

    let payload = RelationshipIdentityPayload {
        relationship_type: relationship_type.as_str(),
        source_hash: source.as_hash().as_bytes(),
        target_hash: target.as_hash().as_bytes(),
        properties,
        context_string,
        nonce,
    };
    let bytes = serde_json::to_vec(&payload).expect("serialization should not fail");
    let hash = ContentAddressingSystem::hash_content(&bytes);
    RelationshipId::from_hash(hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::entity::{EntityType, compute_entity_id};

    fn make_entity_id(name: &str) -> EntityId {
        let props: HashMap<String, PropertyValue> =
            [("name".into(), PropertyValue::String(name.into()))]
                .into_iter()
                .collect();
        compute_entity_id(&EntityType::new("Node"), &props)
    }

    #[test]
    fn relationship_id_determinism() {
        let src = make_entity_id("A");
        let tgt = make_entity_id("B");
        let rel_type = RelationshipType::new("KNOWS");

        let id1 = compute_relationship_id(&rel_type, &src, &tgt, &HashMap::new(), "ctx", 0);
        let id2 = compute_relationship_id(&rel_type, &src, &tgt, &HashMap::new(), "ctx", 0);
        assert_eq!(id1, id2);
    }

    #[test]
    fn different_nonce_different_id() {
        let src = make_entity_id("A");
        let tgt = make_entity_id("B");
        let rel_type = RelationshipType::new("KNOWS");

        let id1 = compute_relationship_id(&rel_type, &src, &tgt, &HashMap::new(), "ctx", 0);
        let id2 = compute_relationship_id(&rel_type, &src, &tgt, &HashMap::new(), "ctx", 1);
        assert_ne!(id1, id2, "Different nonces must produce different IDs");
    }

    #[test]
    fn relationship_type_as_str() {
        let t = RelationshipType::new("WORKS_AT");
        assert_eq!(t.as_str(), "WORKS_AT");
    }
}
