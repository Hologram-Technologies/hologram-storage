//! Conformance test suite for temporal-graph
//!
//! Tests that implementations satisfy the temporal knowledge graph contract invariants.

use std::collections::HashMap;

/// Trait that implementations must satisfy for graph conformance testing.
pub trait TemporalGraphConformance {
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

    fn get_entity_version(
        instance: &Self::Instance,
        id: &Self::EntityId,
    ) -> Result<Option<u64>, Self::Error>;

    fn get_entity_type(
        instance: &Self::Instance,
        id: &Self::EntityId,
    ) -> Result<Option<String>, Self::Error>;

    fn update_entity(
        instance: &mut Self::Instance,
        id: &Self::EntityId,
        properties: HashMap<String, String>,
        author: &str,
        message: &str,
    ) -> Result<(), Self::Error>;

    fn delete_entity(
        instance: &mut Self::Instance,
        id: &Self::EntityId,
        author: &str,
        message: &str,
    ) -> Result<(), Self::Error>;

    fn entity_exists(
        instance: &Self::Instance,
        id: &Self::EntityId,
    ) -> Result<bool, Self::Error>;

    fn create_relationship(
        instance: &mut Self::Instance,
        relationship_type: &str,
        source: &Self::EntityId,
        target: &Self::EntityId,
        properties: HashMap<String, String>,
        context_string: &str,
        author: &str,
        message: &str,
    ) -> Result<Self::RelationshipId, Self::Error>;

    fn relationship_exists(
        instance: &Self::Instance,
        id: &Self::RelationshipId,
    ) -> Result<bool, Self::Error>;

    fn commit_count(instance: &Self::Instance) -> usize;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_conformance_test<T: TemporalGraphConformance>() {
        // lexicon::tag("conformance.graph.create_retrieve")
        test_create_and_retrieve_entity::<T>();

        // lexicon::tag("conformance.graph.idempotent_create")
        test_idempotent_entity_creation::<T>();

        // lexicon::tag("conformance.graph.update_versions")
        test_update_increments_version::<T>();

        // lexicon::tag("conformance.graph.referential_integrity")
        test_relationship_referential_integrity::<T>();

        // lexicon::tag("conformance.graph.cascade_delete")
        test_cascade_delete::<T>();

        // lexicon::tag("conformance.graph.mutation_creates_commit")
        test_mutation_creates_commit::<T>();

        // lexicon::tag("conformance.graph.update_deleted_entity")
        test_update_deleted_entity_fails::<T>();

        // lexicon::tag("conformance.graph.multi_edge")
        test_multiple_relationships_same_entities::<T>();
    }

    // lexicon::tag("conformance.graph.create_retrieve")
    fn test_create_and_retrieve_entity<T: TemporalGraphConformance>() {
        let mut instance = T::create_instance();
        let props: HashMap<String, String> =
            [("name".into(), "Alice".into())].into_iter().collect();

        let entity_id = T::create_entity(&mut instance, "Person", props, "test", "create Alice")
            .expect("Should create entity");

        assert!(
            T::entity_exists(&instance, &entity_id).expect("Should check existence"),
            "Entity must exist after creation"
        );

        let version = T::get_entity_version(&instance, &entity_id)
            .expect("Should get version")
            .expect("Entity should exist");
        assert_eq!(version, 0, "New entity must be at version 0");

        let entity_type = T::get_entity_type(&instance, &entity_id)
            .expect("Should get type")
            .expect("Entity should exist");
        assert_eq!(entity_type, "Person", "Entity type must match");
    }

    // lexicon::tag("conformance.graph.idempotent_create")
    fn test_idempotent_entity_creation<T: TemporalGraphConformance>() {
        let mut instance = T::create_instance();
        let props: HashMap<String, String> =
            [("name".into(), "Alpha".into())].into_iter().collect();

        let id1 =
            T::create_entity(&mut instance, "Project", props.clone(), "test", "create project")
                .expect("Should create entity");
        let commits_after_first = T::commit_count(&instance);

        let id2 = T::create_entity(&mut instance, "Project", props, "test", "create project again")
            .expect("Should return existing entity");

        assert_eq!(id1, id2, "Same type + properties must produce same ID");
        assert_eq!(
            T::commit_count(&instance),
            commits_after_first,
            "No new commit for idempotent creation"
        );
    }

    // lexicon::tag("conformance.graph.update_versions")
    fn test_update_increments_version<T: TemporalGraphConformance>() {
        let mut instance = T::create_instance();
        let props: HashMap<String, String> =
            [("name".into(), "Bob".into())].into_iter().collect();
        let entity_id =
            T::create_entity(&mut instance, "Person", props, "test", "create Bob")
                .expect("Should create entity");

        let new_props: HashMap<String, String> = [
            ("name".into(), "Bob".into()),
            ("role".into(), "Engineer".into()),
        ]
        .into_iter()
        .collect();
        T::update_entity(&mut instance, &entity_id, new_props, "test", "promote Bob")
            .expect("Should update entity");

        let version = T::get_entity_version(&instance, &entity_id)
            .expect("Should get version")
            .expect("Entity should exist");
        assert_eq!(version, 1, "Version must increment after update");
    }

    // lexicon::tag("conformance.graph.referential_integrity")
    fn test_relationship_referential_integrity<T: TemporalGraphConformance>() {
        let mut instance = T::create_instance();
        let source_id = T::create_entity(
            &mut instance,
            "Person",
            [("name".into(), "Alice".into())].into_iter().collect(),
            "test",
            "create source",
        )
        .expect("Should create source");

        let target_id = T::create_entity(
            &mut instance,
            "Company",
            [("name".into(), "Acme".into())].into_iter().collect(),
            "test",
            "create target",
        )
        .expect("Should create target");

        let rel_id = T::create_relationship(
            &mut instance,
            "WORKS_AT",
            &source_id,
            &target_id,
            HashMap::new(),
            "Alice works at Acme",
            "test",
            "create relationship",
        )
        .expect("Should create relationship with valid entities");

        assert!(
            T::relationship_exists(&instance, &rel_id).expect("Should check relationship"),
            "Relationship must exist"
        );
    }

    // lexicon::tag("conformance.graph.cascade_delete")
    fn test_cascade_delete<T: TemporalGraphConformance>() {
        let mut instance = T::create_instance();
        let a_id = T::create_entity(
            &mut instance,
            "Person",
            [("name".into(), "A".into())].into_iter().collect(),
            "test",
            "create A",
        )
        .expect("Should create A");

        let b_id = T::create_entity(
            &mut instance,
            "Person",
            [("name".into(), "B".into())].into_iter().collect(),
            "test",
            "create B",
        )
        .expect("Should create B");

        let rel_id = T::create_relationship(
            &mut instance,
            "KNOWS",
            &a_id,
            &b_id,
            HashMap::new(),
            "A knows B",
            "test",
            "create rel",
        )
        .expect("Should create relationship");

        T::delete_entity(&mut instance, &a_id, "test", "delete A")
            .expect("Should delete entity A");

        assert!(
            !T::entity_exists(&instance, &a_id).expect("Should check existence"),
            "Deleted entity must not exist"
        );
        assert!(
            !T::relationship_exists(&instance, &rel_id).expect("Should check relationship"),
            "Cascaded relationship must not exist"
        );
        assert!(
            T::entity_exists(&instance, &b_id).expect("Should check existence"),
            "Undeleted entity B must still exist"
        );
    }

    // lexicon::tag("conformance.graph.mutation_creates_commit")
    fn test_mutation_creates_commit<T: TemporalGraphConformance>() {
        let mut instance = T::create_instance();
        assert_eq!(T::commit_count(&instance), 0, "No commits initially");

        T::create_entity(
            &mut instance,
            "Node",
            HashMap::new(),
            "test",
            "first create",
        )
        .expect("Should create entity");

        assert_eq!(
            T::commit_count(&instance),
            1,
            "One commit after entity creation"
        );
    }

    // lexicon::tag("conformance.graph.update_deleted_entity")
    fn test_update_deleted_entity_fails<T: TemporalGraphConformance>() {
        let mut instance = T::create_instance();
        let entity_id = T::create_entity(
            &mut instance,
            "Temp",
            HashMap::new(),
            "test",
            "create temp",
        )
        .expect("Should create entity");

        T::delete_entity(&mut instance, &entity_id, "test", "delete temp")
            .expect("Should delete entity");

        let result = T::update_entity(
            &mut instance,
            &entity_id,
            [("key".into(), "value".into())].into_iter().collect(),
            "test",
            "update deleted",
        );
        assert!(
            result.is_err(),
            "Updating a deleted entity must return an error"
        );
    }

    // lexicon::tag("conformance.graph.multi_edge")
    fn test_multiple_relationships_same_entities<T: TemporalGraphConformance>() {
        let mut instance = T::create_instance();
        let a_id = T::create_entity(
            &mut instance,
            "Person",
            [("name".into(), "A".into())].into_iter().collect(),
            "test",
            "create A",
        )
        .expect("Should create A");

        let b_id = T::create_entity(
            &mut instance,
            "Person",
            [("name".into(), "B".into())].into_iter().collect(),
            "test",
            "create B",
        )
        .expect("Should create B");

        let rel1 = T::create_relationship(
            &mut instance,
            "KNOWS",
            &a_id,
            &b_id,
            HashMap::new(),
            "A knows B",
            "test",
            "rel1",
        )
        .expect("Should create first relationship");

        let rel2 = T::create_relationship(
            &mut instance,
            "MANAGES",
            &a_id,
            &b_id,
            HashMap::new(),
            "A manages B",
            "test",
            "rel2",
        )
        .expect("Should create second relationship");

        assert_ne!(rel1, rel2, "Different relationship types must have distinct IDs");
        assert!(T::relationship_exists(&instance, &rel1).expect("check"));
        assert!(T::relationship_exists(&instance, &rel2).expect("check"));
    }

    // Template for implementations to run all conformance tests
    // lexicon::tag("conformance.graph.run_all")
    #[test]
    fn test_conformance_placeholder() {
        // This test should be overridden by implementations
        // run_conformance_test::<YourImplementation>();
        panic!("Conformance tests must be run by concrete implementations");
    }
}
