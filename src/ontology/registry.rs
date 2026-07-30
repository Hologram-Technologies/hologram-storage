use crate::error::StorageError;
use crate::graph::entity::EntityId;

use super::db::OntologicalGraphDb;
use super::fiber::BindingSet;
use super::pipeline::QueryConstraint;

/// A resolver handles one or more types of `QueryConstraint`.
///
/// Implementations provide the domain-specific logic for binding a particular
/// fiber: e.g., an ontology-hierarchy resolver handles `OfClass`, while a
/// graph-traversal resolver handles `RelatedTo`.
///
/// Corresponds to the Prism dispatch operator **δ**: routes query fragments
/// to the appropriate handler with priority ordering.
pub trait Resolver: Send + Sync {
    /// Return `true` if this resolver can handle the given constraint.
    fn can_resolve(&self, constraint: &QueryConstraint) -> bool;

    /// Resolve the constraint against the database, returning matching entity IDs.
    ///
    /// Implementations may consult `bindings` to narrow the search space
    /// (e.g., restrict to entities already grounded by a class fiber).
    fn resolve(
        &self,
        constraint: &QueryConstraint,
        db: &OntologicalGraphDb,
        bindings: &BindingSet,
    ) -> Result<Vec<EntityId>, StorageError>;

    /// Human-readable name for logging and observability.
    fn name(&self) -> &str;
}

/// A `Resolver` paired with its dispatch priority.
///
/// Higher priority values are evaluated first. When multiple resolvers
/// can handle a constraint, the highest-priority one wins.
pub struct ResolverEntry {
    pub resolver: Box<dyn Resolver>,
    pub priority: u32,
}

/// Immutable dispatch table mapping `QueryConstraint` types to resolver handlers.
///
/// Implements the Prism dispatch operator **δ**: routes each constraint in a
/// `ConstrainedQuery` to the appropriate `Resolver` in priority order.
///
/// Build with [`ResolverRegistry::new()`] + [`ResolverRegistry::register()`],
/// then freeze by passing to a `PipelineSession`.
pub struct ResolverRegistry {
    /// Entries sorted by descending priority (highest first).
    entries: Vec<ResolverEntry>,
}

impl ResolverRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Register a resolver at the given priority (builder pattern).
    ///
    /// The registry re-sorts on every insertion to maintain priority order.
    pub fn register(mut self, resolver: Box<dyn Resolver>, priority: u32) -> Self {
        self.entries.push(ResolverEntry { resolver, priority });
        self.entries
            .sort_by_key(|entry| std::cmp::Reverse(entry.priority));
        self
    }

    /// Find the highest-priority resolver that can handle `constraint`.
    pub fn dispatch(&self, constraint: &QueryConstraint) -> Option<&dyn Resolver> {
        self.entries
            .iter()
            .find(|e| e.resolver.can_resolve(constraint))
            .map(|e| e.resolver.as_ref())
    }

    /// Resolve a constraint using the best registered resolver.
    ///
    /// Returns `Ok(None)` if no resolver can handle the constraint.
    pub fn resolve(
        &self,
        constraint: &QueryConstraint,
        db: &OntologicalGraphDb,
        bindings: &BindingSet,
    ) -> Result<Option<Vec<EntityId>>, StorageError> {
        match self.dispatch(constraint) {
            Some(resolver) => Ok(Some(resolver.resolve(constraint, db, bindings)?)),
            None => Ok(None),
        }
    }

    /// Number of registered resolvers.
    pub fn resolver_count(&self) -> usize {
        self.entries.len()
    }
}

impl Default for ResolverRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::entity::EntityId;
    use crate::ontology::class::ClassId;
    use crate::ontology::pipeline::QueryConstraint;

    /// A test resolver that handles only `OfClass` constraints.
    struct ClassResolver;

    impl Resolver for ClassResolver {
        fn can_resolve(&self, constraint: &QueryConstraint) -> bool {
            matches!(constraint, QueryConstraint::OfClass(_))
        }

        fn resolve(
            &self,
            constraint: &QueryConstraint,
            db: &OntologicalGraphDb,
            _bindings: &BindingSet,
        ) -> Result<Vec<EntityId>, StorageError> {
            match constraint {
                QueryConstraint::OfClass(class) => db.entities_by_class(class),
                _ => Ok(Vec::new()),
            }
        }

        fn name(&self) -> &str {
            "ClassResolver"
        }
    }

    /// A higher-priority resolver that also claims `OfClass`.
    struct HighPriorityResolver;

    impl Resolver for HighPriorityResolver {
        fn can_resolve(&self, c: &QueryConstraint) -> bool {
            matches!(c, QueryConstraint::OfClass(_))
        }
        fn resolve(
            &self,
            _c: &QueryConstraint,
            _db: &OntologicalGraphDb,
            _b: &BindingSet,
        ) -> Result<Vec<EntityId>, StorageError> {
            Ok(Vec::new()) // returns empty — just to test priority
        }
        fn name(&self) -> &str {
            "HighPriorityResolver"
        }
    }

    #[test]
    fn dispatch_selects_highest_priority() {
        let registry = ResolverRegistry::new()
            .register(Box::new(ClassResolver), 10)
            .register(Box::new(HighPriorityResolver), 20);

        let constraint = QueryConstraint::OfClass(ClassId::new("X"));
        let resolver = registry.dispatch(&constraint).unwrap();
        assert_eq!(resolver.name(), "HighPriorityResolver");
    }

    #[test]
    fn dispatch_none_when_no_match() {
        let registry = ResolverRegistry::new();
        let constraint = QueryConstraint::HasProperty {
            key: "foo".into(),
            value: crate::graph::entity::PropertyValue::Boolean(true),
        };
        assert!(registry.dispatch(&constraint).is_none());
    }

    #[test]
    fn resolver_count() {
        let registry = ResolverRegistry::new()
            .register(Box::new(ClassResolver), 1)
            .register(Box::new(HighPriorityResolver), 2);
        assert_eq!(registry.resolver_count(), 2);
    }
}
