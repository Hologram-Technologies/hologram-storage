use std::collections::HashSet;

use crate::error::StorageError;
use crate::graph::entity::EntityId;

use super::fiber::BindingSet;
use super::pipeline::PipelineResult;

/// Composes results from multiple parallel pipeline sub-sessions (operator κ).
///
/// In the Prism model, a `SharedContext` can be split into k disjoint
/// `ContextLease` partitions (lease partition λ_k). Each partition is
/// resolved independently by a sub-session. `SessionComposer` merges the
/// results, enforcing **SR_8** tower consistency:
/// no contradicting fiber bindings across sessions.
///
/// The composed entity set is the *intersection* of all sub-session entity
/// sets — entities that satisfy every partition's constraints.
pub struct SessionComposer {
    results: Vec<PipelineResult>,
}

impl SessionComposer {
    pub fn new() -> Self {
        Self {
            results: Vec::new(),
        }
    }

    /// Add a completed pipeline result for composition.
    pub fn add_result(mut self, result: PipelineResult) -> Self {
        self.results.push(result);
        self
    }

    /// Compose all sub-session results via the κ merge operator.
    ///
    /// Returns `StorageError::ContextViolation` (SR_8 violation) if any
    /// two sub-sessions produced conflicting bindings for the same fiber.
    ///
    /// The composed entity set is the **intersection** of each sub-session's
    /// entity list: only entities present in *all* sessions are returned.
    pub fn compose(self) -> Result<ComposedResult, StorageError> {
        let count = self.results.len();
        let mut merged_bindings = BindingSet::new();
        let mut entity_sets: Vec<Vec<EntityId>> = Vec::new();
        let mut total_saturation = 0.0f32;

        for result in self.results {
            total_saturation += result.saturation;
            // SR_8: merge enforces tower consistency — conflicts raise an error.
            merged_bindings.merge(result.bindings)?;
            entity_sets.push(result.entities);
        }

        // Intersect entity lists: keep entities present across all sub-sessions.
        let entities: Vec<EntityId> = if entity_sets.is_empty() {
            Vec::new()
        } else {
            let first: HashSet<_> = entity_sets[0].iter().cloned().collect();
            first
                .into_iter()
                .filter(|e| entity_sets[1..].iter().all(|s| s.contains(e)))
                .collect()
        };

        let avg_saturation = if count > 0 {
            total_saturation / count as f32
        } else {
            1.0
        };

        Ok(ComposedResult {
            entities,
            merged_bindings,
            avg_saturation,
            session_count: count,
        })
    }
}

impl Default for SessionComposer {
    fn default() -> Self {
        Self::new()
    }
}

/// The result of composing multiple pipeline sub-sessions.
#[derive(Debug)]
pub struct ComposedResult {
    /// Entities present in all sub-sessions (intersection — SR_8 consistent).
    pub entities: Vec<EntityId>,
    /// Merged binding set (all fibers across all sessions).
    pub merged_bindings: BindingSet,
    /// Average saturation across all sub-sessions.
    pub avg_saturation: f32,
    /// Number of sub-sessions composed.
    pub session_count: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::entity::{EntityType, compute_entity_id};
    use crate::ontology::class::ClassId;
    use crate::ontology::fiber::{BindingValue, FiberId};
    use crate::ontology::pipeline::{PipelineStage, PipelineResult};

    fn make_entity(name: &str) -> EntityId {
        use std::collections::HashMap;
        use crate::graph::entity::PropertyValue;
        compute_entity_id(
            &EntityType::new("Node"),
            &[("name".to_string(), PropertyValue::String(name.into()))]
                .into_iter()
                .collect::<HashMap<_, _>>(),
        )
    }

    fn make_result(entities: Vec<EntityId>, fiber: &str, saturation: f32) -> PipelineResult {
        let mut bindings = BindingSet::new();
        bindings
            .bind(
                FiberId::new(fiber),
                BindingValue::Class(ClassId::new("X")),
            )
            .unwrap();
        PipelineResult {
            entities,
            bindings,
            saturation,
            stage: PipelineStage::Complete,
        }
    }

    #[test]
    fn compose_intersection_of_two_sessions() {
        let a = make_entity("a");
        let b = make_entity("b");
        let c = make_entity("c");

        // Session 1 returns [a, b]; session 2 returns [b, c].
        // Intersection = [b].
        let r1 = make_result(vec![a.clone(), b.clone()], "fiber:1", 1.0);
        let r2 = make_result(vec![b.clone(), c.clone()], "fiber:2", 1.0);

        let composed = SessionComposer::new()
            .add_result(r1)
            .add_result(r2)
            .compose()
            .unwrap();

        assert_eq!(composed.session_count, 2);
        assert_eq!(composed.entities.len(), 1);
        assert_eq!(composed.entities[0], b);
        assert!((composed.avg_saturation - 1.0).abs() < f32::EPSILON);
        // Merged bindings should have both fibers.
        assert!(composed.merged_bindings.is_bound(&FiberId::new("fiber:1")));
        assert!(composed.merged_bindings.is_bound(&FiberId::new("fiber:2")));
    }

    #[test]
    fn compose_empty_yields_empty() {
        let composed = SessionComposer::new().compose().unwrap();
        assert!(composed.entities.is_empty());
        assert_eq!(composed.session_count, 0);
        assert!((composed.avg_saturation - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn compose_sr8_conflict_raises_error() {
        // Both sessions bind the same fiber to different values.
        let mut b1 = BindingSet::new();
        b1.bind(FiberId::new("f"), BindingValue::Class(ClassId::new("X")))
            .unwrap();
        let mut b2 = BindingSet::new();
        b2.bind(FiberId::new("f"), BindingValue::Class(ClassId::new("Y")))
            .unwrap();

        let r1 = PipelineResult {
            entities: vec![],
            bindings: b1,
            saturation: 1.0,
            stage: PipelineStage::Complete,
        };
        let r2 = PipelineResult {
            entities: vec![],
            bindings: b2,
            saturation: 1.0,
            stage: PipelineStage::Complete,
        };

        let result = SessionComposer::new()
            .add_result(r1)
            .add_result(r2)
            .compose();

        assert!(result.is_err(), "SR_8 conflict should return an error");
    }
}
