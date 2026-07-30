# hologram-storage

A content-addressed, temporal knowledge graph database with an OWL-inspired ontology layer and a Prism algebraic resolution runtime. Built for the UOR platform, where data is physically separated by ontological class into per-class CAS (Content Addressing System) partitions.

## Repository gates

This repository follows a model-first conformance workflow. Capabilities are
registered in `model/ids.toml`, described by tagged Gherkin scenarios under
`features/suites/`, and exercised by tests whose names end in the matching ID.
`CONFORMANCE.md` is generated from the model.

```sh
just vv          # formatting, model, lint, tests, features, and BDD
just model-write # regenerate CONFORMANCE.md after model changes
just deny        # optional cargo-deny dependency audit
```

## Architecture

```
                        PipelineSession (Prism)
              (ConstrainedQuery → 5-stage resolution → PipelineCertificate)
                    /           |            \
             ResolverRegistry  SessionComposer  FiberBudget / BindingSet
                    |
                          OntologicalGraphDb
                    (per-class CAS partitions + ontology)
                                |
                        TemporalGraphDb
                  (entities, relationships, commits)
                    /           |            \
    ContentAddressingSystem  ContextDatabase  KvStorage
         (blake3 CAS)       (HEAD pointers)  (indexes)

    codec (standalone primitives): NativeCompression (flate2 deflate)
                                   RkyvStrategy (rkyv 0.8 zero-copy)
```

The `codec` primitives are self-contained building blocks — the CAS stores raw
bytes and does not compress on its own. Every mutation creates an immutable,
content-addressed snapshot. Old data is never overwritten. The full history of every entity and relationship is preserved and queryable by version number or timestamp.

## Distribution

`hologram-storage` is a **single-node library by design.** Multi-node concerns —
replication (RF=3 triplication), sharding, distributed query, and compute — live
in the sibling [`hologram-network`](https://github.com/Hologram-Technologies/hologram-network)
crate, which depends on this one. No node, cluster, or replication concept exists
in this crate, and none is planned to.

The seam between the two layers is the byte-level **`AsyncBackend`** trait (`async`
feature). `hologram-network` supplies a *replicated* backend that implements
`AsyncBackend`, so a backend-generic CAS/graph triplicates transparently when
configured with it — the distribution logic stays entirely network-side.

> **Status: planned, not yet implemented.** The design for genuine durable RF=3
> replication (quorum writes, a library-owned node runtime, anti-entropy, hinted
> handoff, and a real QUIC transport) is captured in
> [`docs/superpowers/specs/2026-07-29-distributed-triplication-design.md`](docs/superpowers/specs/2026-07-29-distributed-triplication-design.md),
> tracked by epics [hologram-storage#5](https://github.com/Hologram-Technologies/hologram-storage/issues/5)
> (storage seams) and [hologram-network#10](https://github.com/Hologram-Technologies/hologram-network/issues/10)
> (distributed layer).

## Quick Start

Requires Rust edition 2024 (MSRV 1.89).

```toml
# Cargo.toml
[dependencies]
hologram-storage = { path = "../hologram-storage" }

# Enable the async feature for AsyncBackend + SyncBackendAdapter (tokio required)
hologram-storage = { path = "../hologram-storage", features = ["async"] }
```

### Basic Graph Operations

```rust
use hologram_storage::{TemporalGraphDb, EntityType, PropertyValue};
use std::collections::HashMap;

let mut db = TemporalGraphDb::new();

// Create entities (idempotent: same type + props = same ID)
let alice_id = db.create_entity(
    EntityType::new("Person"),
    HashMap::from([
        ("name".into(), PropertyValue::String("Alice".into())),
        ("age".into(), PropertyValue::Integer(30)),
    ]),
    "system",
    "create Alice",
).unwrap();

let bob_id = db.create_entity(
    EntityType::new("Person"),
    HashMap::from([("name".into(), PropertyValue::String("Bob".into()))]),
    "system",
    "create Bob",
).unwrap();

// Create a relationship
use hologram_storage::RelationshipType;
let rel_id = db.create_relationship(
    RelationshipType::new("KNOWS"),
    alice_id.clone(),
    bob_id.clone(),
    HashMap::new(),
    "default",
    "system",
    "Alice knows Bob",
).unwrap();

// Update creates a new version (v0 -> v1), preserving history
db.update_entity(
    &alice_id,
    HashMap::from([
        ("name".into(), PropertyValue::String("Alice".into())),
        ("age".into(), PropertyValue::Integer(31)),
    ]),
    "system",
    "birthday",
).unwrap();

// Query history
let history = db.entity_history(&alice_id).unwrap();
assert_eq!(history.len(), 2); // v0 and v1

// Time-travel: get entity at version 0
let v0 = db.entity_at_version(&alice_id, 0).unwrap().unwrap();
assert_eq!(v0.properties["age"], PropertyValue::Integer(30));
```

### Graph Traversal

```rust
use hologram_storage::{Direction, TraversalQuery};

// Direct neighbors
let neighbors = db.neighbors(&alice_id, Direction::Outgoing).unwrap();

// BFS traversal with depth limit
let result = db.traverse(TraversalQuery {
    start: alice_id.clone(),
    direction: Direction::Outgoing,
    relationship_filter: None,
    max_depth: 3,
    entity_type_filter: None,
}).unwrap();
```

### Ontology with Per-Class CAS Partitions

```rust
use hologram_storage::{
    Ontology, ClassId, ClassDefinition,
    DataPropertyDefinition, ObjectPropertyDefinition,
    PropertyId, DataType, CardinalityConstraint,
    PropertyCharacteristic, OntologicalGraphDb,
    InferenceEngine, OntologyValidator,
};

// Define an ontology
let animal = ClassId::new("Animal");
let ontology = Ontology::new("zoo")
    .define_class(
        ClassDefinition::new(animal.clone())
            .set_abstract(true)
            .with_label("Animal"),
    )
    .define_class(
        ClassDefinition::new(ClassId::new("Dog"))
            .with_super_class(animal.clone()),
    )
    .define_class(
        ClassDefinition::new(ClassId::new("Cat"))
            .with_super_class(animal.clone()),
    )
    .define_data_property(
        DataPropertyDefinition::new(
            PropertyId::new("name"), "name", DataType::String,
        )
        .with_domain(animal.clone())
        .with_cardinality(CardinalityConstraint::at_least(1)),
    )
    .define_object_property(
        ObjectPropertyDefinition::new(
            PropertyId::new("friendsWith"), "FRIENDS_WITH",
        )
        .with_domain(animal.clone())
        .with_range(animal)
        .with_characteristic(PropertyCharacteristic::Symmetric),
    );

// Each concrete class gets its own CAS partition
let mut db = OntologicalGraphDb::new(ontology);

// CAS["Dog"] partition exists; CAS["Animal"] does not (abstract)
assert!(db.class_cas(&ClassId::new("Dog")).is_some());
assert!(db.class_cas(&ClassId::new("Animal")).is_none());

// Entities are stored in their leaf class partition
let rex = db.create_entity(
    &ClassId::new("Dog"),
    HashMap::from([("name".into(), PropertyValue::String("Rex".into()))]),
    "vet", "register Rex",
).unwrap();

let whiskers = db.create_entity(
    &ClassId::new("Cat"),
    HashMap::from([("name".into(), PropertyValue::String("Whiskers".into()))]),
    "vet", "register Whiskers",
).unwrap();

// Query by ancestor class unions descendant partitions
let all_animals = db.entities_by_class(&ClassId::new("Animal")).unwrap();
assert_eq!(all_animals.len(), 2); // Rex + Whiskers

// Direct class query
let dogs_only = db.entities_in_class(&ClassId::new("Dog")).unwrap();
assert_eq!(dogs_only.len(), 1); // Rex only

// Validate against ontology constraints
let validator = OntologyValidator::new(&db);
let violations = validator.validate_all().unwrap();

// Inference engine for hierarchy reasoning
let mut engine = InferenceEngine::new(db.ontology().clone());
assert!(engine.is_subclass_of(&ClassId::new("Dog"), &ClassId::new("Animal")));
```

### Prism Resolution Pipeline

The Prism layer adds **declarative, constraint-based querying** on top of the ontological graph. Instead of navigating edges manually, you express what you want and the pipeline resolves it in five deterministic stages:

```
Dispatching → Grounding → Resolving → Accumulating → Projecting → Complete | Failed
```

Each constraint in the query is a **fiber** — a dimension that must be resolved. The `FiberBudget` tracks which fibers are required; the `BindingSet` records which have been resolved. Saturation σ = bound_fibers / total_fibers. When σ = 1, the pipeline is complete and a `PipelineCertificate` can be issued attesting the pipeline unification identity **PP_1**: `κ(λ_k(α*(ι(s,·))), C) = resolve(s, C)`.

```rust
use hologram_storage::{
    ConstrainedQuery, PipelineSession, PipelineStage,
    PipelineCertificate, ContentAddressingSystem,
};
use hologram_storage::graph::relationship::RelationshipType;
use hologram_storage::graph::traversal::Direction;

// Build a declarative query — each constraint becomes one fiber in the FiberBudget
let query = ConstrainedQuery::new()
    .with_class(ClassId::new("Dog"))                              // fiber: class:Dog
    .with_property("name", PropertyValue::String("Rex".into()))  // fiber: prop:name
    .with_limit(10);

// Run the 5-stage pipeline
let result = PipelineSession::new(&db, query).run().unwrap();

assert_eq!(result.stage, PipelineStage::Complete); // σ = 1 — all fibers bound
assert_eq!(result.saturation, 1.0);
println!("Found {} entities", result.entities.len());

// Issue a PipelineCertificate when σ = 1 (attests PP_1, PI_5, PA_4)
let query_hash = vec![0u8; 32]; // in practice: hash of the serialized query
let context_hash = db.head_commit().map(|h| h.as_bytes().to_vec());
let mut cert_store = ContentAddressingSystem::new();

let cert = PipelineCertificate::issue(
    query_hash,
    context_hash,
    result.bindings,
    result.saturation,
    0, // issued_at Unix nanoseconds
).unwrap();

// Content-addressed: same query + context + bindings → same certificate hash
let cert_hash = cert.store(&mut cert_store).unwrap();
```

You can also query with relationship constraints:

```rust
let query = ConstrainedQuery::new()
    .with_class(ClassId::new("Person"))
    .with_relationship(company_id, RelationshipType::new("WORKS_AT"), Direction::Outgoing);

let result = PipelineSession::new(&db, query).run().unwrap();
// Returns only Person entities connected to company_id via WORKS_AT
```

#### Parallel Sub-Sessions and Session Composition

For large queries, split the `FiberBudget` into k disjoint lease partitions (λ_k) and resolve them in parallel sub-sessions. `SessionComposer` merges results via operator κ, enforcing **SR-8 tower consistency** (no conflicting bindings):

```rust
use hologram_storage::{ConstrainedQuery, PipelineSession, SessionComposer};

let r1 = PipelineSession::new(&db, ConstrainedQuery::new().with_class(ClassId::new("Dog")))
    .run().unwrap();
let r2 = PipelineSession::new(&db, ConstrainedQuery::new().with_class(ClassId::new("Cat")))
    .run().unwrap();

// κ merge: intersection of entity sets + merged binding set (SR-8 checked)
let composed = SessionComposer::new()
    .add_result(r1)
    .add_result(r2)
    .compose()
    .unwrap();

println!("Composed {} sessions, avg σ = {:.2}", composed.session_count, composed.avg_saturation);
```

#### Custom Resolvers via ResolverRegistry

Register domain-specific handlers that the pipeline's Dispatching stage routes to. Higher priority wins when multiple resolvers can handle the same constraint:

```rust
use hologram_storage::{
    Resolver, ResolverRegistry, QueryConstraint, OntologicalGraphDb,
    BindingSet, EntityId, StorageError,
};

struct MyClassResolver;

impl Resolver for MyClassResolver {
    fn can_resolve(&self, c: &QueryConstraint) -> bool {
        matches!(c, QueryConstraint::OfClass(_))
    }
    fn resolve(
        &self, c: &QueryConstraint, db: &OntologicalGraphDb, _: &BindingSet,
    ) -> Result<Vec<EntityId>, StorageError> {
        match c {
            QueryConstraint::OfClass(class) => db.entities_by_class(class),
            _ => Ok(vec![]),
        }
    }
    fn name(&self) -> &str { "MyClassResolver" }
}

let registry = ResolverRegistry::new()
    .register(Box::new(MyClassResolver), 100); // priority 100 — evaluated first
```

## Module Reference

Every public type below is also re-exported at the crate root, so
`use hologram_storage::Backend;` works regardless of the module path shown.
The `Module` column gives the canonical path within the crate.

### Core Storage Primitives

| Module | Type | Description |
|--------|------|-------------|
| `storage::backend` | `Backend` trait | Low-level byte-oriented `get`/`put`/`delete`/`exists`/`list_keys`/`clear`/`size` |
| `storage::backend` | `InMemoryBackend` | HashMap-backed implementation |
| `storage::backend` | `AsyncBackend` trait | Async variant of `Backend` with `&self` for `Arc`-shared access (`async` feature) |
| `storage::backend` | `SyncBackendAdapter<B>` | Wraps any `Backend` in `Arc<tokio::sync::Mutex>` to implement `AsyncBackend` (`async` feature) |
| `storage::blob` | `BlobStorage` | Binary blob storage with auto-incrementing `BlobId` |
| `storage::content` | `ContentAddressingSystem` | blake3 content-addressed immutable storage |
| `storage::content` | `ContentHash` | 32-byte blake3 hash wrapper |
| `codec::compression` | `NativeCompression` | Deterministic deflate compression via flate2 |
| `storage::kv` | `KvStorage<K, V>` | Generic typed key-value store |
| `storage::generic` | `TypeGenericStorage<K, V>` | Trait for type-generic storage with iterators; `InMemoryGenericStorage<K, V>` implements it |
| `storage::context` | `ContextDatabase<K, V>` | Value storage with per-key isolated metadata (`Context`) |
| `codec::serialization` | `SerializationStrategy` | Trait with `RkyvStrategy` implementation (rkyv 0.8) |

### Entity & Relationship Model

| Module | Type | Description |
|--------|------|-------------|
| `graph::entity` | `EntityId` | Content-addressed identifier: `hash(type + sorted_properties)` |
| `graph::entity` | `EntityType` | Classification label (string wrapper) |
| `graph::entity` | `PropertyValue` | Enum: `String`, `Integer`, `Float`, `Boolean`, `Bytes`, `List` |
| `graph::entity` | `EntitySnapshot` | Immutable versioned entity state stored in CAS |
| `graph::entity` | `Entity` | Live record with HEAD hash pointer |
| `graph::relationship` | `RelationshipId` | Content-addressed with nonce for multi-edge support |
| `graph::relationship` | `RelationshipType` | Semantic edge label |
| `graph::relationship` | `Relationship` | Live record with source, target, HEAD hash |
| `graph::relationship` | `RelationshipSnapshot` | Immutable versioned relationship state stored in CAS |

### Temporal Graph Database

| Module | Type | Description |
|--------|------|-------------|
| `graph::db` | `TemporalGraphDb` | Full graph engine composing CAS + ContextDatabase + KvStorage |
| `graph::temporal` | `Timestamp` | Nanosecond-precision time point |
| `graph::temporal` | `CommitData` | Immutable commit record (parent, timestamp, author, ops) |
| `graph::temporal` | `CommitOperation` | Create/Update/Delete for entities and relationships |
| `graph::temporal` | `Clock` trait | Time source abstraction (`SystemClock`, `TestClock`) |
| `graph::traversal` | `TraversalQuery` | BFS config: start, direction, filters, `max_depth: usize` |
| `graph::traversal` | `TraversalResult` | Paths and visited entity set |
| `graph::traversal` | `Direction` | `Outgoing`, `Incoming`, `Both` |

### Ontology Semantic Layer

| Module | Type | Description |
|--------|------|-------------|
| `ontology` | `Ontology` | Schema container: classes, properties, restrictions |
| `ontology` | `OntologyId` | Content-addressed ontology snapshot identifier |
| `ontology::class` | `ClassId` | Bidirectional mapping to `EntityType` |
| `ontology::class` | `ClassDefinition` | Hierarchy, labels, `is_abstract` flag |
| `ontology::property` | `DataPropertyDefinition` | Maps entities to literal values with domain/range/cardinality |
| `ontology::property` | `ObjectPropertyDefinition` | Maps entities to entities with characteristics |
| `ontology::property` | `PropertyCharacteristic` | `Transitive`, `Symmetric`, `InverseOf`, `Functional`, `InverseFunctional` |
| `ontology::restriction` | `Restriction` | OWL-style: `AllValuesFrom`, `SomeValuesFrom`, `HasValue`, cardinality |
| `ontology::db` | `OntologicalGraphDb` | Per-class CAS partitions wrapping `TemporalGraphDb` |
| `ontology::inference` | `InferenceEngine` | Cached hierarchy traversal, property inheritance, transitive/symmetric/inverse reasoning |
| `ontology::validation` | `OntologyValidator` | Constraint checking: type, cardinality, domain/range, restrictions |
| `ontology::validation` | `ViolationKind` | `UnknownClass`, `TypeMismatch`, `CardinalityViolation`, etc. |

### Prism Resolution Layer

| Module | Type | Description |
|--------|------|-------------|
| `ontology::fiber` | `FiberId` | Identifies one dimension (constraint) of a query |
| `ontology::fiber` | `FiberBudget` | Set of fibers that must be resolved; supports λ_k lease partition |
| `ontology::fiber` | `BindingSet` | Monotonically growing map of fiber → resolved value (α operator, SR-1) |
| `ontology::fiber` | `BindingValue` | Resolved value: `Entity`, `Property`, `Class`, `Relationship`, or `EntitySet` |
| `ontology::pipeline` | `ConstrainedQuery` | Declarative query as a set of typed constraints; each becomes a fiber |
| `ontology::pipeline` | `QueryConstraint` | `OfClass`, `HasProperty`, `RelatedTo` |
| `ontology::pipeline` | `PipelineSession` | Drives a query through the 5 Prism stages; implements PP_1 |
| `ontology::pipeline` | `PipelineStage` | `Dispatching` → `Grounding` → `Resolving` → `Accumulating` → `Projecting` → `Complete` \| `Failed` |
| `ontology::pipeline` | `PipelineResult` | Resolved entities, final `BindingSet`, saturation σ |
| `ontology::certificate` | `PipelineCertificate` | Proof of σ = 1; content-addressed; attests PP_1, PI_5, PA_4 |
| `ontology::certificate` | `AttestationId` | `PP1`, `PI5`, `PA4` |
| `ontology::registry` | `Resolver` trait | Domain-specific constraint handler (dispatch operator δ) |
| `ontology::registry` | `ResolverRegistry` | Priority-ordered dispatch table for `QueryConstraint` routing |
| `ontology::session` | `SessionComposer` | Merges parallel sub-session results via κ; enforces SR-8 tower consistency |
| `ontology::session` | `ComposedResult` | Intersected entities, merged bindings, avg saturation across sessions |

### Error Handling

| Module | Type | Description |
|--------|------|-------------|
| `error` | `StorageError` | 14-variant enum covering all failure modes |
| `error` | `ErrorCategory` | `Recoverable`, `Unrecoverable`, `Transient`, `Configuration`, `Network`, `Storage` |

## Design Principles

### Content-Addressable Everything

All data is stored via blake3 content hashing (UOR Amendment 43). Entities, relationship snapshots, commits, and ontology schemas are all content-addressed. This provides:

- **Integrity**: any data can be verified against its hash
- **Deduplication**: identical content stored once
- **Immutability**: CAS entries are never overwritten
- **Determinism**: same inputs always produce same identifiers

### Per-Class CAS Partitions

The ontology layer physically separates data by class type. Each concrete (non-abstract) class in the ontology gets its own `ContentAddressingSystem` instance:

```
CAS["Dog"]    -> { hash(Rex_snapshot) -> bytes }
CAS["Cat"]    -> { hash(Whiskers_snapshot) -> bytes }
CAS["Animal"] -> (no partition -- abstract class)
```

Querying an ancestor class resolves through the ontology hierarchy to union over all descendant partitions. This enables per-class storage policies, efficient scoped queries, and type-structural data organization.

### Append-Only Temporal Model

Every mutation creates a new immutable snapshot linked to its predecessor via `parent_hash`. The live entity record's `head_hash` is updated to point to the latest snapshot. History is never lost:

```
v0 (created) <- v1 (updated name) <- v2 (updated age) <- HEAD
```

Each mutation also produces a `CommitData` record stored in the CAS, forming a complete audit trail with author, message, timestamp, and the specific operations performed.

### Referential Integrity

- Creating a relationship validates that both source and target entities exist
- Deleting an entity cascade-deletes all its incoming and outgoing relationships
- All deletions preserve data in the CAS (snapshots remain content-addressed)

### Idempotent Identity

`EntityId` is derived from `hash(entity_type + sorted_properties)`. Creating the same entity twice returns the same ID without creating a duplicate. `RelationshipId` includes a nonce to support multiple edges of the same type between the same entities.

## Dependencies

| Crate | Version | Purpose |
|-------|---------|---------|
| `blake3` | 1 | blake3 content hashing (UOR Amendment 43) |
| `serde` | 1 | Serialization framework (with derive) |
| `serde_json` | 1 | JSON serialization for snapshots and commits |
| `thiserror` | 2 | Error type derivation |
| `flate2` | 1 | Deterministic deflate compression |
| `rkyv` | 0.8 | Zero-copy serialization strategy |
| `async-trait` | 0.1 | `AsyncBackend` trait (`async` feature) |
| `tokio` | 1 | Async runtime + sync primitives (`async` feature) |

## Quality Gates

```bash
cargo fmt -- --check       # formatting
cargo clippy -- -D warnings # lints
cargo test                  # 200 tests
```

## Specifications

Contract specifications live in `specs/contracts/`:

| Contract | Scope |
|----------|-------|
| `hologram-storage-contract.toml` | Core storage operations and invariants |
| `hologram-storage-context-database.toml` | Context isolation and metadata |
| `hologram-native-compression.toml` | Compression determinism |
| `hologram-temporal-graph.toml` | Temporal graph semantics |
| `hologram-graph-traversal.toml` | Traversal behavior |
| `hologram-graph-versioning.toml` | Version chain integrity |

## License

See the project root for license information.
