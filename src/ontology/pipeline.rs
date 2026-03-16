use crate::error::StorageError;
use crate::graph::entity::{EntityId, PropertyValue};
use crate::graph::relationship::RelationshipType;
use crate::graph::traversal::Direction;

use super::class::ClassId;
use super::db::OntologicalGraphDb;
use super::fiber::{BindingSet, BindingValue, FiberBudget, FiberId};

/// A typed constraint within a `ConstrainedQuery`.
///
/// Each constraint defines one fiber in the `FiberBudget`. The pipeline
/// resolves constraints in stage order: class constraints during Grounding,
/// property and relationship constraints during Resolving.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum QueryConstraint {
    /// Result must be an instance of this class (or a subclass).
    OfClass(ClassId),
    /// Result must have this property key bound to exactly this value.
    HasProperty { key: String, value: PropertyValue },
    /// Result must be connected to `target` via `relationship` in `direction`.
    RelatedTo {
        target: EntityId,
        relationship: RelationshipType,
        direction: Direction,
    },
}

impl QueryConstraint {
    /// Derive a stable, human-readable `FiberId` for this constraint.
    pub fn fiber_id(&self) -> FiberId {
        match self {
            QueryConstraint::OfClass(id) => FiberId::new(format!("class:{id}")),
            QueryConstraint::HasProperty { key, .. } => FiberId::new(format!("prop:{key}")),
            QueryConstraint::RelatedTo {
                relationship,
                direction,
                ..
            } => FiberId::new(format!("rel:{}:{direction:?}", relationship.as_str())),
        }
    }
}

/// A declarative query expressing a desired state as a set of typed constraints.
///
/// Unlike `TraversalQuery` (which navigates edges), a `ConstrainedQuery` declares
/// *what* results must satisfy and lets the pipeline resolve them progressively.
/// Each constraint becomes a fiber in the `FiberBudget`. Resolution is complete
/// (σ = 1) when every fiber is bound.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ConstrainedQuery {
    pub constraints: Vec<QueryConstraint>,
    pub limit: Option<usize>,
}

impl ConstrainedQuery {
    pub fn new() -> Self {
        Self {
            constraints: Vec::new(),
            limit: None,
        }
    }

    pub fn with_class(mut self, class: ClassId) -> Self {
        self.constraints.push(QueryConstraint::OfClass(class));
        self
    }

    pub fn with_property(mut self, key: impl Into<String>, value: PropertyValue) -> Self {
        self.constraints.push(QueryConstraint::HasProperty {
            key: key.into(),
            value,
        });
        self
    }

    pub fn with_relationship(
        mut self,
        target: EntityId,
        relationship: RelationshipType,
        direction: Direction,
    ) -> Self {
        self.constraints.push(QueryConstraint::RelatedTo {
            target,
            relationship,
            direction,
        });
        self
    }

    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = Some(limit);
        self
    }

    /// Build a `FiberBudget` from this query's constraints.
    ///
    /// One fiber per constraint; the budget tracks which must be resolved.
    pub fn fiber_budget(&self) -> FiberBudget {
        let mut budget = FiberBudget::new();
        for constraint in &self.constraints {
            budget.add_fiber(constraint.fiber_id());
        }
        budget
    }
}

impl Default for ConstrainedQuery {
    fn default() -> Self {
        Self::new()
    }
}

/// The deterministic stages of a Prism resolution pipeline.
///
/// Transitions are monotonic: a stage can only advance, never retreat.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PipelineStage {
    /// Routing constraints to resolvers; building the FiberBudget.
    Dispatching,
    /// Instantiating the query against the current context (BaseContext).
    Grounding,
    /// Applying inference rules to derive additional bindings.
    Resolving,
    /// Merging all derived bindings into the monotonic BindingSet.
    Accumulating,
    /// Projecting the final answer from the accumulated bindings.
    Projecting,
    /// Pipeline completed with σ = 1; `PipelineCertificate` may be issued.
    Complete,
    /// Pipeline failed to reach σ = 1.
    Failed(String),
}

/// The outcome of a completed pipeline run.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct PipelineResult {
    /// Entities satisfying all constraints.
    pub entities: Vec<EntityId>,
    /// Final accumulated binding set.
    pub bindings: BindingSet,
    /// Saturation at completion (1.0 = all fibers bound, i.e. σ = 1).
    pub saturation: f32,
    /// Final stage reached.
    pub stage: PipelineStage,
}

/// A single pipeline execution session.
///
/// Drives a `ConstrainedQuery` through the five Prism stages:
///
/// ```text
/// Dispatching → Grounding → Resolving → Accumulating → Projecting → Complete | Failed
/// ```
///
/// Implements the pipeline unification identity **PP_1**:
/// `κ(λ_k(α*(ι(s,·))), C) = resolve(s, C)`
///
/// The pipeline is purely additive (SR_1): each stage can only add
/// bindings, never remove them.
pub struct PipelineSession<'a> {
    db: &'a OntologicalGraphDb,
    query: ConstrainedQuery,
    /// Current pipeline stage.
    pub stage: PipelineStage,
    /// Fibers that must be resolved for σ = 1.
    pub budget: FiberBudget,
    /// Monotonically growing binding set (α operator).
    pub bindings: BindingSet,
}

impl<'a> PipelineSession<'a> {
    pub fn new(db: &'a OntologicalGraphDb, query: ConstrainedQuery) -> Self {
        let budget = query.fiber_budget();
        Self {
            db,
            query,
            stage: PipelineStage::Dispatching,
            budget,
            bindings: BindingSet::new(),
        }
    }

    /// Saturation σ at the current point in the pipeline.
    pub fn saturation(&self) -> f32 {
        self.bindings.saturation(&self.budget)
    }

    /// Run the full pipeline and return the result.
    ///
    /// Stage progression:
    /// 1. **Dispatching** — validate constraints; the FiberBudget is already built.
    /// 2. **Grounding** — resolve `OfClass` constraints → initial candidate set.
    /// 3. **Resolving** — filter by `HasProperty` and `RelatedTo` constraints.
    /// 4. **Accumulating** — all bindings have been added monotonically above.
    /// 5. **Projecting** — apply `limit` and compute final saturation.
    pub fn run(mut self) -> Result<PipelineResult, StorageError> {
        // ── Stage 1: Dispatching ────────────────────────────────────────
        self.stage = PipelineStage::Dispatching;
        // Budget already built in `new()`; nothing else to do here.

        // ── Stage 2: Grounding ──────────────────────────────────────────
        self.stage = PipelineStage::Grounding;

        let mut candidates: Vec<EntityId> = {
            // Find OfClass constraints and build the initial candidate set.
            let mut class_candidates: Option<Vec<EntityId>> = None;

            for constraint in &self.query.constraints {
                if let QueryConstraint::OfClass(class) = constraint {
                    let entities = self.db.entities_by_class(class)?;
                    // Bind this fiber (EntitySet).
                    self.bindings.bind(
                        constraint.fiber_id(),
                        BindingValue::EntitySet(entities.clone()),
                    )?;
                    class_candidates = Some(match class_candidates {
                        None => entities,
                        // Multiple OfClass constraints → intersection.
                        Some(existing) => existing
                            .into_iter()
                            .filter(|e| {
                                // Already resolved entities from the new set.
                                // Cheap linear scan; candidate sets are small.
                                self.bindings
                                    .get(&constraint.fiber_id())
                                    .and_then(|bv| {
                                        if let BindingValue::EntitySet(set) = bv {
                                            Some(set.contains(e))
                                        } else {
                                            None
                                        }
                                    })
                                    .unwrap_or(false)
                            })
                            .collect(),
                    });
                }
            }

            match class_candidates {
                Some(c) => c,
                None => {
                    // No class constraint → start from all concrete-class entities.
                    let mut all = Vec::new();
                    for class in self.db.ontology().concrete_classes() {
                        all.extend(self.db.entities_in_class(&class)?);
                    }
                    all
                }
            }
        };

        // ── Stage 3: Resolving ──────────────────────────────────────────
        self.stage = PipelineStage::Resolving;

        for constraint in &self.query.constraints {
            match constraint {
                QueryConstraint::OfClass(_) => {
                    // Already handled in Grounding.
                }

                QueryConstraint::HasProperty { key, value } => {
                    let mut next = Vec::new();
                    for entity_id in &candidates {
                        if let Some(snapshot) = self.db.get_entity_snapshot(entity_id)?
                            && snapshot.properties.get(key) == Some(value)
                        {
                            next.push(entity_id.clone());
                        }
                    }
                    self.bindings
                        .bind(constraint.fiber_id(), BindingValue::Property(value.clone()))?;
                    candidates = next;
                }

                QueryConstraint::RelatedTo {
                    target,
                    relationship,
                    direction,
                } => {
                    let mut next = Vec::new();
                    for entity_id in &candidates {
                        let rel_ids =
                            self.db
                                .relationships_of(entity_id, *direction, Some(relationship))?;
                        let connected = rel_ids.iter().any(|rel_id| {
                            self.db
                                .get_relationship(rel_id)
                                .ok()
                                .flatten()
                                .map(|rel| match direction {
                                    Direction::Outgoing => &rel.target == target,
                                    Direction::Incoming => &rel.source == target,
                                    Direction::Both => {
                                        &rel.target == target || &rel.source == target
                                    }
                                })
                                .unwrap_or(false)
                        });
                        if connected {
                            next.push(entity_id.clone());
                        }
                    }
                    self.bindings
                        .bind(constraint.fiber_id(), BindingValue::Entity(target.clone()))?;
                    candidates = next;
                }
            }
        }

        // ── Stage 4: Accumulating ───────────────────────────────────────
        // Bindings have been added incrementally throughout Grounding and
        // Resolving (monotonically — SR_1). Nothing additional to do here.
        self.stage = PipelineStage::Accumulating;

        // ── Stage 5: Projecting ─────────────────────────────────────────
        self.stage = PipelineStage::Projecting;

        if let Some(limit) = self.query.limit {
            candidates.truncate(limit);
        }

        let saturation = self.saturation();
        let final_stage = if self.bindings.is_saturated(&self.budget) {
            PipelineStage::Complete
        } else {
            PipelineStage::Failed(format!(
                "incomplete resolution: σ={saturation:.3} ({}/{} fibers bound)",
                self.bindings.bound_count(),
                self.budget.len()
            ))
        };
        self.stage = final_stage.clone();

        Ok(PipelineResult {
            entities: candidates,
            bindings: self.bindings,
            saturation,
            stage: final_stage,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::graph::entity::PropertyValue;
    use crate::ontology::Ontology;
    use crate::ontology::class::ClassDefinition;

    fn person_ontology() -> Ontology {
        Ontology::new("test").define_class(ClassDefinition::new(ClassId::new("Person")))
    }

    #[test]
    fn constrained_query_builder() {
        let q = ConstrainedQuery::new()
            .with_class(ClassId::new("Person"))
            .with_property("age", PropertyValue::Integer(30))
            .with_limit(10);

        assert_eq!(q.constraints.len(), 2);
        assert_eq!(q.limit, Some(10));

        let budget = q.fiber_budget();
        assert_eq!(budget.len(), 2);
    }

    #[test]
    fn pipeline_resolves_class_constraint() {
        let ont = person_ontology();
        let mut db = OntologicalGraphDb::new(ont);

        db.create_entity(
            &ClassId::new("Person"),
            [("name".into(), PropertyValue::String("Alice".into()))]
                .into_iter()
                .collect(),
            "test",
            "Alice",
        )
        .unwrap();

        let query = ConstrainedQuery::new().with_class(ClassId::new("Person"));
        let result = PipelineSession::new(&db, query).run().unwrap();

        assert_eq!(result.entities.len(), 1);
        assert_eq!(result.saturation, 1.0);
        assert_eq!(result.stage, PipelineStage::Complete);
    }

    #[test]
    fn pipeline_filters_by_property() {
        let ont = person_ontology();
        let mut db = OntologicalGraphDb::new(ont);

        db.create_entity(
            &ClassId::new("Person"),
            [
                ("name".into(), PropertyValue::String("Alice".into())),
                ("age".into(), PropertyValue::Integer(30)),
            ]
            .into_iter()
            .collect(),
            "test",
            "Alice",
        )
        .unwrap();
        db.create_entity(
            &ClassId::new("Person"),
            [
                ("name".into(), PropertyValue::String("Bob".into())),
                ("age".into(), PropertyValue::Integer(25)),
            ]
            .into_iter()
            .collect(),
            "test",
            "Bob",
        )
        .unwrap();

        let query = ConstrainedQuery::new()
            .with_class(ClassId::new("Person"))
            .with_property("age", PropertyValue::Integer(30));

        let result = PipelineSession::new(&db, query).run().unwrap();
        assert_eq!(result.entities.len(), 1);
        assert_eq!(result.saturation, 1.0);
    }

    #[test]
    fn pipeline_empty_class_yields_no_results() {
        let ont = person_ontology();
        let db = OntologicalGraphDb::new(ont);

        let query = ConstrainedQuery::new().with_class(ClassId::new("Person"));
        let result = PipelineSession::new(&db, query).run().unwrap();
        assert!(result.entities.is_empty());
        assert_eq!(result.stage, PipelineStage::Complete);
    }

    #[test]
    fn pipeline_limit_applied() {
        let ont = person_ontology();
        let mut db = OntologicalGraphDb::new(ont);

        for i in 0..5 {
            db.create_entity(
                &ClassId::new("Person"),
                [("name".into(), PropertyValue::String(format!("Person{i}")))]
                    .into_iter()
                    .collect(),
                "test",
                &format!("p{i}"),
            )
            .unwrap();
        }

        let query = ConstrainedQuery::new()
            .with_class(ClassId::new("Person"))
            .with_limit(3);
        let result = PipelineSession::new(&db, query).run().unwrap();
        assert_eq!(result.entities.len(), 3);
    }

    #[test]
    fn pipeline_filters_by_relationship() {
        use crate::graph::relationship::RelationshipType;

        let ont = Ontology::new("test")
            .define_class(ClassDefinition::new(ClassId::new("Person")))
            .define_class(ClassDefinition::new(ClassId::new("Company")));
        let mut db = OntologicalGraphDb::new(ont);

        let alice = db
            .create_entity(
                &ClassId::new("Person"),
                [("name".into(), PropertyValue::String("Alice".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "Alice",
            )
            .unwrap();
        let _bob = db
            .create_entity(
                &ClassId::new("Person"),
                [("name".into(), PropertyValue::String("Bob".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "Bob",
            )
            .unwrap();
        let acme = db
            .create_entity(
                &ClassId::new("Company"),
                [("name".into(), PropertyValue::String("Acme".into()))]
                    .into_iter()
                    .collect(),
                "test",
                "Acme",
            )
            .unwrap();

        // Only Alice works at Acme
        db.create_relationship(
            RelationshipType::new("WORKS_AT"),
            alice.clone(),
            acme.clone(),
            HashMap::new(),
            "ctx",
            "test",
            "alice->acme",
        )
        .unwrap();

        let query = ConstrainedQuery::new()
            .with_class(ClassId::new("Person"))
            .with_relationship(acme, RelationshipType::new("WORKS_AT"), Direction::Outgoing);

        let result = PipelineSession::new(&db, query).run().unwrap();
        assert_eq!(result.entities.len(), 1);
        assert_eq!(result.entities[0], alice);
    }
}
