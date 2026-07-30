pub mod codec;
pub mod error;
pub mod graph;
pub mod ontology;
pub mod storage;

pub use codec::{NativeCompression, RkyvStrategy, SerializationStrategy};
pub use error::{ErrorCategory, StorageError};
pub use graph::TemporalGraphDb;
pub use graph::entity::{Entity, EntityId, EntitySnapshot, EntityType, PropertyValue};
pub use graph::relationship::{
    Relationship, RelationshipId, RelationshipSnapshot, RelationshipType,
};
pub use graph::temporal::{
    Clock, CommitData, CommitEvent, CommitOperation, SystemClock, TestClock, Timestamp,
};
pub use graph::traversal::{Direction, PathStep, TraversalQuery, TraversalResult};
#[cfg(feature = "async")]
pub use storage::{AsyncBackend, SyncBackendAdapter};
pub use storage::{
    Backend, BlobId, BlobStorage, ContentAddressingSystem, ContentHash, Context, ContextDatabase,
    InMemoryBackend, InMemoryGenericStorage, KvStorage, TypeGenericStorage,
};

// Ontology semantic layer
pub use ontology::{
    CardinalityConstraint, ClassDefinition, ClassId, ClassRestriction, DataPropertyDefinition,
    DataType, InferenceEngine, ObjectPropertyDefinition, OntologicalGraphDb, OntologyValidator,
    PropertyCharacteristic, PropertyId, Restriction, Violation, ViolationKind,
};
pub use ontology::{Ontology, OntologyId};

// Prism resolution layer
pub use ontology::{
    AttestationId, BindingSet, BindingValue, ComposedResult, ConstrainedQuery, FiberBudget,
    FiberId, PipelineCertificate, PipelineResult, PipelineSession, PipelineStage, QueryConstraint,
    Resolver, ResolverRegistry, SessionComposer,
};
