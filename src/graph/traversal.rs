use super::entity::{EntityId, EntityType};
use super::relationship::{RelationshipId, RelationshipType};

/// Direction filter for graph traversal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Direction {
    Outgoing,
    Incoming,
    Both,
}

/// A single step in a traversal path.
#[derive(Debug, Clone)]
pub struct PathStep {
    pub entity_id: EntityId,
    pub relationship: Option<RelationshipId>,
    pub relationship_type: Option<RelationshipType>,
}

/// Query builder for graph traversals.
#[derive(Debug, Clone)]
pub struct TraversalQuery {
    pub start: EntityId,
    pub direction: Direction,
    pub relationship_filter: Option<Vec<RelationshipType>>,
    pub max_depth: usize,
    pub entity_type_filter: Option<Vec<EntityType>>,
}

/// Result of a traversal operation.
#[derive(Debug, Clone)]
pub struct TraversalResult {
    pub paths: Vec<Vec<PathStep>>,
    pub visited_entities: Vec<EntityId>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_equality() {
        assert_eq!(Direction::Outgoing, Direction::Outgoing);
        assert_ne!(Direction::Outgoing, Direction::Incoming);
        assert_ne!(Direction::Both, Direction::Outgoing);
    }

    #[test]
    fn traversal_query_construction() {
        use crate::graph::entity::compute_entity_id;
        use std::collections::HashMap;

        let entity_type = EntityType::new("Node");
        let id = compute_entity_id(&entity_type, &HashMap::new());
        let query = TraversalQuery {
            start: id,
            direction: Direction::Outgoing,
            relationship_filter: None,
            max_depth: 3,
            entity_type_filter: None,
        };
        assert_eq!(query.max_depth, 3);
        assert_eq!(query.direction, Direction::Outgoing);
    }
}
