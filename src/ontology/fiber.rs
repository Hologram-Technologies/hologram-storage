use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::error::StorageError;
use crate::graph::entity::{EntityId, PropertyValue};
use crate::graph::relationship::RelationshipType;

use super::class::ClassId;

/// Identifies a single dimension (fiber) of a resolution query.
///
/// Each constraint in a `ConstrainedQuery` generates a `FiberId`. The
/// `FiberBudget` declares which fibers must be resolved; the `BindingSet`
/// records which have been resolved and to what value.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FiberId(String);

impl FiberId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for FiberId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The resolved value a fiber can be bound to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BindingValue {
    Entity(EntityId),
    Property(PropertyValue),
    Class(ClassId),
    Relationship(RelationshipType),
    /// A resolved set of candidate entities (used for class/constraint fibers).
    EntitySet(Vec<EntityId>),
}

/// Monotonically growing set of fiber bindings — the accumulation operator α.
///
/// Enforces **SR_1** (saturation monotonicity): once a fiber is bound it
/// cannot be unbound or rebound to a different value. Rebinding to the
/// identical value is idempotent and succeeds.
///
/// Saturation σ = bound_required_fibers / total_required_fibers ∈ [0,1].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BindingSet {
    bindings: HashMap<FiberId, BindingValue>,
}

impl BindingSet {
    pub fn new() -> Self {
        Self::default()
    }

    /// Bind a fiber to a value.
    ///
    /// Returns `StorageError::ContextViolation` (SR_1 violation) if the
    /// fiber is already bound to a *different* value.
    pub fn bind(&mut self, fiber: FiberId, value: BindingValue) -> Result<(), StorageError> {
        match self.bindings.get(&fiber) {
            None => {
                self.bindings.insert(fiber, value);
                Ok(())
            }
            Some(existing) if existing == &value => Ok(()), // idempotent
            Some(_) => Err(StorageError::ContextViolation {
                detail: format!(
                    "SR_1 violation: fiber '{fiber}' is already bound to a different value"
                ),
            }),
        }
    }

    /// Retrieve the binding for a fiber.
    pub fn get(&self, fiber: &FiberId) -> Option<&BindingValue> {
        self.bindings.get(fiber)
    }

    /// True if the fiber has been bound.
    pub fn is_bound(&self, fiber: &FiberId) -> bool {
        self.bindings.contains_key(fiber)
    }

    /// Total number of fibers currently bound.
    pub fn bound_count(&self) -> usize {
        self.bindings.len()
    }

    /// Saturation σ: fraction of `budget`'s required fibers that are bound.
    ///
    /// Returns 1.0 when the budget is empty (vacuously satisfied).
    pub fn saturation(&self, budget: &FiberBudget) -> f32 {
        let total = budget.len();
        if total == 0 {
            return 1.0;
        }
        let bound = budget
            .required()
            .iter()
            .filter(|f| self.is_bound(f))
            .count();
        bound as f32 / total as f32
    }

    /// True iff all required fibers in `budget` are bound (σ = 1).
    pub fn is_saturated(&self, budget: &FiberBudget) -> bool {
        budget.required().iter().all(|f| self.is_bound(f))
    }

    /// Merge another `BindingSet` into this one (session composition κ).
    ///
    /// Enforces **SR_8** (tower consistency): returns an error if any fiber
    /// is bound to conflicting values across the two sets.
    pub fn merge(&mut self, other: BindingSet) -> Result<(), StorageError> {
        for (fiber, value) in other.bindings {
            self.bind(fiber, value)?;
        }
        Ok(())
    }

    /// Read-only access to all bindings.
    pub fn bindings(&self) -> &HashMap<FiberId, BindingValue> {
        &self.bindings
    }
}

/// Declares which fibers must be resolved for a pipeline to reach σ = 1.
///
/// Built automatically from a `ConstrainedQuery` at dispatch time.
///
/// **PL_1** — budget conservation: partitioning preserves the total fiber count.
/// **PL_2** — disjointness: each fiber appears in exactly one lease partition.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct FiberBudget {
    required: HashSet<FiberId>,
}

impl FiberBudget {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_fiber(&mut self, fiber: FiberId) {
        self.required.insert(fiber);
    }

    pub fn required(&self) -> &HashSet<FiberId> {
        &self.required
    }

    pub fn len(&self) -> usize {
        self.required.len()
    }

    pub fn is_empty(&self) -> bool {
        self.required.is_empty()
    }

    /// Partition into `k` disjoint sub-budgets (lease partition λ_k).
    ///
    /// Satisfies PL_1 (total fibers conserved) and PL_2 (disjoint coverage).
    /// Round-robin assignment is deterministic given a consistent iteration order.
    pub fn partition(&self, k: usize) -> Vec<FiberBudget> {
        if k == 0 {
            return Vec::new();
        }
        let mut partitions: Vec<FiberBudget> = (0..k).map(|_| FiberBudget::new()).collect();
        // Sort for determinism; HashSet iteration order is not guaranteed.
        let mut sorted: Vec<&FiberId> = self.required.iter().collect();
        sorted.sort_by_key(|f| f.as_str());
        for (i, fiber) in sorted.into_iter().enumerate() {
            partitions[i % k].add_fiber(fiber.clone());
        }
        partitions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binding_set_bind_and_get() {
        let mut bs = BindingSet::new();
        let fid = FiberId::new("class:Person");
        let val = BindingValue::Class(ClassId::new("Person"));
        bs.bind(fid.clone(), val.clone()).unwrap();
        assert_eq!(bs.get(&fid), Some(&val));
    }

    #[test]
    fn binding_set_idempotent_rebind() {
        let mut bs = BindingSet::new();
        let fid = FiberId::new("f1");
        let val = BindingValue::Class(ClassId::new("X"));
        bs.bind(fid.clone(), val.clone()).unwrap();
        // Same value again — should succeed
        bs.bind(fid, val).unwrap();
    }

    #[test]
    fn binding_set_sr1_violation() {
        let mut bs = BindingSet::new();
        let fid = FiberId::new("f1");
        bs.bind(fid.clone(), BindingValue::Class(ClassId::new("X")))
            .unwrap();
        let result = bs.bind(fid, BindingValue::Class(ClassId::new("Y")));
        assert!(result.is_err());
    }

    #[test]
    fn saturation_tracking() {
        let mut budget = FiberBudget::new();
        budget.add_fiber(FiberId::new("a"));
        budget.add_fiber(FiberId::new("b"));

        let mut bs = BindingSet::new();
        assert_eq!(bs.saturation(&budget), 0.0);

        bs.bind(FiberId::new("a"), BindingValue::Class(ClassId::new("X")))
            .unwrap();
        assert!((bs.saturation(&budget) - 0.5).abs() < f32::EPSILON);
        assert!(!bs.is_saturated(&budget));

        bs.bind(FiberId::new("b"), BindingValue::Class(ClassId::new("Y")))
            .unwrap();
        assert!((bs.saturation(&budget) - 1.0).abs() < f32::EPSILON);
        assert!(bs.is_saturated(&budget));
    }

    #[test]
    fn binding_set_merge_success() {
        let mut a = BindingSet::new();
        a.bind(FiberId::new("x"), BindingValue::Class(ClassId::new("X")))
            .unwrap();

        let mut b = BindingSet::new();
        b.bind(FiberId::new("y"), BindingValue::Class(ClassId::new("Y")))
            .unwrap();

        a.merge(b).unwrap();
        assert!(a.is_bound(&FiberId::new("x")));
        assert!(a.is_bound(&FiberId::new("y")));
    }

    #[test]
    fn binding_set_merge_sr8_conflict() {
        let mut a = BindingSet::new();
        a.bind(FiberId::new("f"), BindingValue::Class(ClassId::new("X")))
            .unwrap();

        let mut b = BindingSet::new();
        b.bind(FiberId::new("f"), BindingValue::Class(ClassId::new("Z")))
            .unwrap();

        assert!(a.merge(b).is_err());
    }

    #[test]
    fn fiber_budget_partition_pl1_pl2() {
        let mut budget = FiberBudget::new();
        for i in 0..6 {
            budget.add_fiber(FiberId::new(format!("f{i}")));
        }

        let partitions = budget.partition(3);
        assert_eq!(partitions.len(), 3);

        // PL_1: total fibers conserved
        let total: usize = partitions.iter().map(|p| p.len()).sum();
        assert_eq!(total, 6);

        // PL_2: each fiber in exactly one partition
        let mut seen = HashSet::new();
        for p in &partitions {
            for f in p.required() {
                assert!(
                    seen.insert(f.clone()),
                    "fiber appears in multiple partitions"
                );
            }
        }
    }

    #[test]
    fn empty_budget_is_saturated() {
        let budget = FiberBudget::new();
        let bs = BindingSet::new();
        assert_eq!(bs.saturation(&budget), 1.0);
        assert!(bs.is_saturated(&budget));
    }
}
