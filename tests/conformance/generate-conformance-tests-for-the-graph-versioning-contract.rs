//! Conformance test suite for graph-versioning
//!
//! Tests that implementations satisfy the temporal versioning contract invariants.

use std::collections::HashMap;

/// Trait that implementations must satisfy for versioning conformance testing.
pub trait GraphVersioningConformance {
    type Instance;
    type EntityId: Clone + Eq + std::hash::Hash + std::fmt::Debug;
    type SnapshotVersion: Clone + std::fmt::Debug;
    type Error: std::fmt::Debug;

    fn create_instance() -> Self::Instance;

    fn create_entity(
        instance: &mut Self::Instance,
        entity_type: &str,
        properties: HashMap<String, String>,
        author: &str,
        message: &str,
    ) -> Result<Self::EntityId, Self::Error>;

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

    fn entity_history_versions(
        instance: &Self::Instance,
        id: &Self::EntityId,
    ) -> Result<Vec<u64>, Self::Error>;

    fn entity_at_version(
        instance: &Self::Instance,
        id: &Self::EntityId,
        version: u64,
    ) -> Result<Option<Self::SnapshotVersion>, Self::Error>;

    fn commit_count(instance: &Self::Instance) -> usize;

    fn commit_has_parent(instance: &Self::Instance, index: usize) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_conformance_test<T: GraphVersioningConformance>() {
        // lexicon::tag("conformance.versioning.initial_version")
        test_initial_version_is_zero::<T>();

        // lexicon::tag("conformance.versioning.monotonic_versions")
        test_monotonic_version_numbers::<T>();

        // lexicon::tag("conformance.versioning.history_order")
        test_history_chronological_order::<T>();

        // lexicon::tag("conformance.versioning.at_version")
        test_entity_at_version::<T>();

        // lexicon::tag("conformance.versioning.version_not_found")
        test_version_not_found::<T>();

        // lexicon::tag("conformance.versioning.commit_chain")
        test_commit_chain::<T>();

        // lexicon::tag("conformance.versioning.single_version_history")
        test_single_version_history::<T>();

        // lexicon::tag("conformance.versioning.rapid_updates")
        test_rapid_updates::<T>();
    }

    // lexicon::tag("conformance.versioning.initial_version")
    fn test_initial_version_is_zero<T: GraphVersioningConformance>() {
        let mut instance = T::create_instance();
        let entity_id = T::create_entity(
            &mut instance,
            "Node",
            HashMap::new(),
            "test",
            "create",
        )
        .expect("Should create entity");

        let versions = T::entity_history_versions(&instance, &entity_id)
            .expect("Should get history");
        assert_eq!(versions, vec![0], "New entity must have only version 0");
    }

    // lexicon::tag("conformance.versioning.monotonic_versions")
    fn test_monotonic_version_numbers<T: GraphVersioningConformance>() {
        let mut instance = T::create_instance();
        let entity_id = T::create_entity(
            &mut instance,
            "Counter",
            HashMap::new(),
            "test",
            "create",
        )
        .expect("Should create entity");

        for i in 1..=5 {
            T::update_entity(
                &mut instance,
                &entity_id,
                [("count".into(), i.to_string())].into_iter().collect(),
                "test",
                &format!("update {i}"),
            )
            .expect("Should update entity");
        }

        let versions = T::entity_history_versions(&instance, &entity_id)
            .expect("Should get history");
        assert_eq!(
            versions,
            vec![0, 1, 2, 3, 4, 5],
            "Versions must be monotonically increasing without gaps"
        );
    }

    // lexicon::tag("conformance.versioning.history_order")
    fn test_history_chronological_order<T: GraphVersioningConformance>() {
        let mut instance = T::create_instance();
        let entity_id = T::create_entity(
            &mut instance,
            "Log",
            HashMap::new(),
            "test",
            "create",
        )
        .expect("Should create entity");

        T::update_entity(&mut instance, &entity_id, HashMap::new(), "test", "u1")
            .expect("Should update");
        T::update_entity(&mut instance, &entity_id, HashMap::new(), "test", "u2")
            .expect("Should update");

        let versions = T::entity_history_versions(&instance, &entity_id)
            .expect("Should get history");

        for w in versions.windows(2) {
            assert!(
                w[0] < w[1],
                "History must be in chronological order: {} should be before {}",
                w[0],
                w[1]
            );
        }
    }

    // lexicon::tag("conformance.versioning.at_version")
    fn test_entity_at_version<T: GraphVersioningConformance>() {
        let mut instance = T::create_instance();
        let entity_id = T::create_entity(
            &mut instance,
            "Doc",
            [("title".into(), "v0".into())].into_iter().collect(),
            "test",
            "create",
        )
        .expect("Should create entity");

        T::update_entity(
            &mut instance,
            &entity_id,
            [("title".into(), "v1".into())].into_iter().collect(),
            "test",
            "update",
        )
        .expect("Should update");

        let snap_v0 = T::entity_at_version(&instance, &entity_id, 0)
            .expect("Should query version 0");
        assert!(snap_v0.is_some(), "Version 0 must exist");

        let snap_v1 = T::entity_at_version(&instance, &entity_id, 1)
            .expect("Should query version 1");
        assert!(snap_v1.is_some(), "Version 1 must exist");
    }

    // lexicon::tag("conformance.versioning.version_not_found")
    fn test_version_not_found<T: GraphVersioningConformance>() {
        let mut instance = T::create_instance();
        let entity_id = T::create_entity(
            &mut instance,
            "Node",
            HashMap::new(),
            "test",
            "create",
        )
        .expect("Should create entity");

        let result = T::entity_at_version(&instance, &entity_id, 999);
        // Should return None or error for non-existent version
        if let Ok(snap) = result {
            assert!(snap.is_none(), "Non-existent version must return None");
        }
        // If it returns Err, that's also acceptable (VersionNotFound)
    }

    // lexicon::tag("conformance.versioning.commit_chain")
    fn test_commit_chain<T: GraphVersioningConformance>() {
        let mut instance = T::create_instance();

        T::create_entity(&mut instance, "A", HashMap::new(), "test", "c1")
            .expect("Should create");
        T::create_entity(&mut instance, "B", HashMap::new(), "test", "c2")
            .expect("Should create");
        T::create_entity(&mut instance, "C", HashMap::new(), "test", "c3")
            .expect("Should create");

        assert_eq!(T::commit_count(&instance), 3, "Should have 3 commits");
        assert!(
            !T::commit_has_parent(&instance, 0),
            "First commit must have no parent"
        );
        assert!(
            T::commit_has_parent(&instance, 1),
            "Second commit must have a parent"
        );
        assert!(
            T::commit_has_parent(&instance, 2),
            "Third commit must have a parent"
        );
    }

    // lexicon::tag("conformance.versioning.single_version_history")
    fn test_single_version_history<T: GraphVersioningConformance>() {
        let mut instance = T::create_instance();
        let entity_id = T::create_entity(
            &mut instance,
            "Singleton",
            HashMap::new(),
            "test",
            "create",
        )
        .expect("Should create entity");

        let versions = T::entity_history_versions(&instance, &entity_id)
            .expect("Should get history");
        assert_eq!(
            versions.len(),
            1,
            "Entity with no updates must have exactly one version"
        );
        assert_eq!(versions[0], 0, "Single version must be 0");
    }

    // lexicon::tag("conformance.versioning.rapid_updates")
    fn test_rapid_updates<T: GraphVersioningConformance>() {
        let mut instance = T::create_instance();
        let entity_id = T::create_entity(
            &mut instance,
            "Rapid",
            HashMap::new(),
            "test",
            "create",
        )
        .expect("Should create entity");

        for i in 1..=20 {
            T::update_entity(
                &mut instance,
                &entity_id,
                [("iteration".into(), i.to_string())].into_iter().collect(),
                "test",
                &format!("rapid update {i}"),
            )
            .expect("Should update entity");
        }

        let versions = T::entity_history_versions(&instance, &entity_id)
            .expect("Should get history");
        assert_eq!(versions.len(), 21, "Must have 21 versions (0 + 20 updates)");

        // Verify monotonic and contiguous
        for (i, v) in versions.iter().enumerate() {
            assert_eq!(*v, i as u64, "Version {i} must equal index");
        }
    }

    // Template for implementations to run all conformance tests
    // lexicon::tag("conformance.versioning.run_all")
    #[test]
    fn test_conformance_placeholder() {
        // This test should be overridden by implementations
        // run_conformance_test::<YourImplementation>();
        panic!("Conformance tests must be run by concrete implementations");
    }
}
