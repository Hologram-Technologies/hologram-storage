//! Conformance test suite for graph-traversal
//!
//! Tests that implementations satisfy the graph traversal contract invariants.

use std::collections::HashMap;

/// Trait that implementations must satisfy for traversal conformance testing.
pub trait GraphTraversalConformance {
    type Instance;
    type EntityId: Clone + Eq + std::hash::Hash + std::fmt::Debug;
    type RelationshipId: Clone + Eq + std::hash::Hash + std::fmt::Debug;
    type Error: std::fmt::Debug;

    fn create_instance() -> Self::Instance;

    fn create_entity(
        instance: &mut Self::Instance,
        entity_type: &str,
        properties: HashMap<String, String>,
        author: &str,
        message: &str,
    ) -> Result<Self::EntityId, Self::Error>;

    fn create_relationship(
        instance: &mut Self::Instance,
        relationship_type: &str,
        source: &Self::EntityId,
        target: &Self::EntityId,
        author: &str,
        message: &str,
    ) -> Result<Self::RelationshipId, Self::Error>;

    /// Returns (relationship_id, neighbor_entity_id) pairs.
    fn neighbors_outgoing(
        instance: &Self::Instance,
        id: &Self::EntityId,
    ) -> Result<Vec<(Self::RelationshipId, Self::EntityId)>, Self::Error>;

    fn neighbors_incoming(
        instance: &Self::Instance,
        id: &Self::EntityId,
    ) -> Result<Vec<(Self::RelationshipId, Self::EntityId)>, Self::Error>;

    /// Traverse from start up to max_depth, return visited entity IDs.
    fn traverse_visited(
        instance: &Self::Instance,
        start: &Self::EntityId,
        max_depth: usize,
    ) -> Result<Vec<Self::EntityId>, Self::Error>;

    fn entities_by_type(
        instance: &Self::Instance,
        entity_type: &str,
    ) -> Result<Vec<Self::EntityId>, Self::Error>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_conformance_test<T: GraphTraversalConformance>() {
        // lexicon::tag("conformance.traversal.outgoing_neighbors")
        test_outgoing_neighbors::<T>();

        // lexicon::tag("conformance.traversal.incoming_neighbors")
        test_incoming_neighbors::<T>();

        // lexicon::tag("conformance.traversal.max_depth")
        test_max_depth_respected::<T>();

        // lexicon::tag("conformance.traversal.depth_zero")
        test_depth_zero::<T>();

        // lexicon::tag("conformance.traversal.cycle_safety")
        test_cycle_safety::<T>();

        // lexicon::tag("conformance.traversal.isolated_entity")
        test_isolated_entity::<T>();

        // lexicon::tag("conformance.traversal.entities_by_type")
        test_entities_by_type::<T>();
    }

    // lexicon::tag("conformance.traversal.outgoing_neighbors")
    fn test_outgoing_neighbors<T: GraphTraversalConformance>() {
        let mut instance = T::create_instance();
        let a = T::create_entity(&mut instance, "Node", [("name".into(), "A".into())].into_iter().collect(), "test", "a")
            .expect("create A");
        let b = T::create_entity(&mut instance, "Node", [("name".into(), "B".into())].into_iter().collect(), "test", "b")
            .expect("create B");
        let c = T::create_entity(&mut instance, "Node", [("name".into(), "C".into())].into_iter().collect(), "test", "c")
            .expect("create C");

        T::create_relationship(&mut instance, "LINKS", &a, &b, "test", "a->b")
            .expect("create rel");
        T::create_relationship(&mut instance, "LINKS", &a, &c, "test", "a->c")
            .expect("create rel");

        let neighbors = T::neighbors_outgoing(&instance, &a).expect("get neighbors");
        let neighbor_ids: Vec<_> = neighbors.iter().map(|(_, eid)| eid.clone()).collect();

        assert_eq!(neighbor_ids.len(), 2, "A must have 2 outgoing neighbors");
        assert!(neighbor_ids.contains(&b), "B must be a neighbor");
        assert!(neighbor_ids.contains(&c), "C must be a neighbor");
    }

    // lexicon::tag("conformance.traversal.incoming_neighbors")
    fn test_incoming_neighbors<T: GraphTraversalConformance>() {
        let mut instance = T::create_instance();
        let a = T::create_entity(&mut instance, "Node", [("name".into(), "A".into())].into_iter().collect(), "test", "a")
            .expect("create A");
        let b = T::create_entity(&mut instance, "Node", [("name".into(), "B".into())].into_iter().collect(), "test", "b")
            .expect("create B");

        T::create_relationship(&mut instance, "LINKS", &b, &a, "test", "b->a")
            .expect("create rel");

        let outgoing = T::neighbors_outgoing(&instance, &a).expect("get outgoing");
        assert!(outgoing.is_empty(), "A must have no outgoing neighbors");

        let incoming = T::neighbors_incoming(&instance, &a).expect("get incoming");
        assert_eq!(incoming.len(), 1, "A must have 1 incoming neighbor");
        assert_eq!(incoming[0].1, b, "Incoming neighbor must be B");
    }

    // lexicon::tag("conformance.traversal.max_depth")
    fn test_max_depth_respected<T: GraphTraversalConformance>() {
        let mut instance = T::create_instance();
        let a = T::create_entity(&mut instance, "Node", [("name".into(), "A".into())].into_iter().collect(), "test", "a")
            .expect("create");
        let b = T::create_entity(&mut instance, "Node", [("name".into(), "B".into())].into_iter().collect(), "test", "b")
            .expect("create");
        let c = T::create_entity(&mut instance, "Node", [("name".into(), "C".into())].into_iter().collect(), "test", "c")
            .expect("create");
        let d = T::create_entity(&mut instance, "Node", [("name".into(), "D".into())].into_iter().collect(), "test", "d")
            .expect("create");

        T::create_relationship(&mut instance, "NEXT", &a, &b, "test", "a->b").expect("rel");
        T::create_relationship(&mut instance, "NEXT", &b, &c, "test", "b->c").expect("rel");
        T::create_relationship(&mut instance, "NEXT", &c, &d, "test", "c->d").expect("rel");

        let visited = T::traverse_visited(&instance, &a, 2).expect("traverse");

        assert!(visited.contains(&a), "Start entity must be visited");
        assert!(visited.contains(&b), "Depth 1 entity must be visited");
        assert!(visited.contains(&c), "Depth 2 entity must be visited");
        assert!(!visited.contains(&d), "Depth 3 entity must NOT be visited at max_depth=2");
    }

    // lexicon::tag("conformance.traversal.depth_zero")
    fn test_depth_zero<T: GraphTraversalConformance>() {
        let mut instance = T::create_instance();
        let a = T::create_entity(&mut instance, "Node", [("name".into(), "A".into())].into_iter().collect(), "test", "a")
            .expect("create");
        let b = T::create_entity(&mut instance, "Node", [("name".into(), "B".into())].into_iter().collect(), "test", "b")
            .expect("create");
        T::create_relationship(&mut instance, "LINKS", &a, &b, "test", "a->b").expect("rel");

        let visited = T::traverse_visited(&instance, &a, 0).expect("traverse");
        assert_eq!(visited.len(), 1, "Depth 0 must visit only start entity");
        assert_eq!(visited[0], a, "Only start entity must be visited");
    }

    // lexicon::tag("conformance.traversal.cycle_safety")
    fn test_cycle_safety<T: GraphTraversalConformance>() {
        let mut instance = T::create_instance();
        let a = T::create_entity(&mut instance, "Node", [("name".into(), "A".into())].into_iter().collect(), "test", "a")
            .expect("create");
        let b = T::create_entity(&mut instance, "Node", [("name".into(), "B".into())].into_iter().collect(), "test", "b")
            .expect("create");
        let c = T::create_entity(&mut instance, "Node", [("name".into(), "C".into())].into_iter().collect(), "test", "c")
            .expect("create");

        T::create_relationship(&mut instance, "NEXT", &a, &b, "test", "a->b").expect("rel");
        T::create_relationship(&mut instance, "NEXT", &b, &c, "test", "b->c").expect("rel");
        T::create_relationship(&mut instance, "NEXT", &c, &a, "test", "c->a").expect("rel");

        // Must terminate without infinite loop
        let visited = T::traverse_visited(&instance, &a, 100).expect("traverse must terminate");
        assert!(visited.contains(&a), "A must be visited");
        assert!(visited.contains(&b), "B must be visited");
        assert!(visited.contains(&c), "C must be visited");
        assert!(visited.len() <= 3, "No entity should appear more than once");
    }

    // lexicon::tag("conformance.traversal.isolated_entity")
    fn test_isolated_entity<T: GraphTraversalConformance>() {
        let mut instance = T::create_instance();
        let a = T::create_entity(&mut instance, "Node", [("name".into(), "Isolated".into())].into_iter().collect(), "test", "a")
            .expect("create");

        let outgoing = T::neighbors_outgoing(&instance, &a).expect("get outgoing");
        assert!(outgoing.is_empty(), "Isolated entity must have no outgoing neighbors");

        let incoming = T::neighbors_incoming(&instance, &a).expect("get incoming");
        assert!(incoming.is_empty(), "Isolated entity must have no incoming neighbors");
    }

    // lexicon::tag("conformance.traversal.entities_by_type")
    fn test_entities_by_type<T: GraphTraversalConformance>() {
        let mut instance = T::create_instance();
        T::create_entity(&mut instance, "Person", [("name".into(), "Alice".into())].into_iter().collect(), "test", "1")
            .expect("create");
        T::create_entity(&mut instance, "Person", [("name".into(), "Bob".into())].into_iter().collect(), "test", "2")
            .expect("create");
        T::create_entity(&mut instance, "Company", [("name".into(), "Acme".into())].into_iter().collect(), "test", "3")
            .expect("create");

        let persons = T::entities_by_type(&instance, "Person").expect("query by type");
        assert_eq!(persons.len(), 2, "Must find 2 Person entities");

        let companies = T::entities_by_type(&instance, "Company").expect("query by type");
        assert_eq!(companies.len(), 1, "Must find 1 Company entity");

        let unknown = T::entities_by_type(&instance, "Unknown").expect("query by type");
        assert!(unknown.is_empty(), "Unknown type must return empty");
    }

    // Template for implementations to run all conformance tests
    // lexicon::tag("conformance.traversal.run_all")
    #[test]
    fn test_conformance_placeholder() {
        // This test should be overridden by implementations
        // run_conformance_test::<YourImplementation>();
        panic!("Conformance tests must be run by concrete implementations");
    }
}
