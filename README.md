# hologram-storage

A content-addressed, temporal knowledge graph database with an OWL-inspired ontology layer. Built for the UOR platform, where data is physically separated by ontological class into per-class CAS (Content Addressing System) partitions.

## Architecture

```
                          OntologicalGraphDb
                    (per-class CAS partitions + ontology)
                                |
                        TemporalGraphDb
                  (entities, relationships, commits)
                    /           |            \
    ContentAddressingSystem  ContextDatabase  KvStorage
         (SHA-256 CAS)      (HEAD pointers)  (indexes)
              |
        NativeCompression
          (flate2 deflate)
```

Every mutation creates an immutable, content-addressed snapshot. Old data is never overwritten. The full history of every entity and relationship is preserved and queryable by version number or timestamp.

## Quick Start

```toml
# Cargo.toml
[dependencies]
hologram-storage = { path = "../hologram-storage" }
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
    max_depth: Some(3),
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

## Module Reference

### Core Storage Primitives

| Module | Type | Description |
|--------|------|-------------|
| `backend` | `Backend` trait | Low-level byte-oriented `get`/`put`/`delete`/`exists` |
| `backend` | `InMemoryBackend` | HashMap-backed implementation |
| `blob` | `BlobStorage` | Binary blob storage with auto-incrementing `BlobId` |
| `content` | `ContentAddressingSystem` | SHA-256 content-addressed immutable storage |
| `content` | `ContentHash` | 32-byte SHA-256 hash wrapper |
| `compression` | `NativeCompression` | Deterministic deflate compression via flate2 |
| `kv` | `KvStorage<K, V>` | Generic typed key-value store |
| `generic` | `TypeGenericStorage<K, V>` | Trait for type-generic storage with iterators |
| `context` | `ContextDatabase<K, V>` | Value storage with per-key isolated metadata (`Context`) |
| `serialization` | `SerializationStrategy` | Trait with `RkyvStrategy` implementation (rkyv 0.8) |

### Entity & Relationship Model

| Module | Type | Description |
|--------|------|-------------|
| `entity` | `EntityId` | Content-addressed identifier: `hash(type + sorted_properties)` |
| `entity` | `EntityType` | Classification label (string wrapper) |
| `entity` | `PropertyValue` | Enum: `String`, `Integer`, `Float`, `Boolean`, `Bytes`, `List` |
| `entity` | `EntitySnapshot` | Immutable versioned entity state stored in CAS |
| `entity` | `Entity` | Live record with HEAD hash pointer |
| `relationship` | `RelationshipId` | Content-addressed with nonce for multi-edge support |
| `relationship` | `RelationshipType` | Semantic edge label |
| `relationship` | `Relationship` | Live record with source, target, HEAD hash |

### Temporal Graph Database

| Module | Type | Description |
|--------|------|-------------|
| `graph` | `TemporalGraphDb` | Full graph engine composing CAS + ContextDatabase + KvStorage |
| `temporal` | `Timestamp` | Nanosecond-precision time point |
| `temporal` | `CommitData` | Immutable commit record (parent, timestamp, author, ops) |
| `temporal` | `CommitOperation` | Create/Update/Delete for entities and relationships |
| `temporal` | `Clock` trait | Time source abstraction (`SystemClock`, `TestClock`) |
| `traversal` | `TraversalQuery` | BFS config: start, direction, filters, max depth |
| `traversal` | `TraversalResult` | Paths and visited entity set |
| `traversal` | `Direction` | `Outgoing`, `Incoming`, `Both` |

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

### Error Handling

| Module | Type | Description |
|--------|------|-------------|
| `error` | `StorageError` | 14-variant enum covering all failure modes |
| `error` | `ErrorCategory` | `Recoverable`, `Unrecoverable`, `Transient`, `Configuration`, `Network`, `Storage` |

## Design Principles

### Content-Addressable Everything

All data is stored via SHA-256 content hashing. Entities, relationship snapshots, commits, and ontology schemas are all content-addressed. This provides:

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
| `sha2` | 0.10 | SHA-256 content hashing |
| `serde` | 1 | Serialization framework (with derive) |
| `serde_json` | 1 | JSON serialization for snapshots and commits |
| `thiserror` | 2 | Error type derivation |
| `flate2` | 1 | Deterministic deflate compression |
| `rkyv` | 0.8 | Zero-copy serialization strategy |

## Quality Gates

```bash
cargo fmt -- --check       # formatting
cargo clippy -- -D warnings # lints
cargo test                  # 176 tests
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
