# Implementation Plan: Ontology Semantic Layer with Per-Class CAS Partitions

## Context

The hologram-storage library has a temporal graph database (`TemporalGraphDb`) with content-addressed entities, typed relationships, traversal, and versioning. However, `EntityType` and `RelationshipType` are opaque strings with no hierarchy, constraints, or semantic meaning.

This plan adds a **full semantic layer** -- OWL-inspired ontology with classes, properties, restrictions, and inference. Critically, following UOR's content-addressable architecture, **data must be physically separated by class** -- each ontological class gets its own CAS partition. Entities are stored in their leaf class partition only; querying an ancestor class resolves through the ontology to union over descendant partitions.

## Core Architectural Principle: Per-Class CAS Partitions

```
Storage layout:
  CAS["Dog"]    -> { hash(Rex_snapshot) -> Rex_snapshot_bytes }
  CAS["Cat"]    -> { hash(Whiskers_snapshot) -> Whiskers_snapshot_bytes }
  CAS["Animal"] -> {} (abstract, no direct instances)

Address: (ClassId, ContentHash) uniquely identifies data
  - Same bytes in Dog vs Cat get DIFFERENT logical addresses
  - Class membership is structural, not a tag

Query: entities_by_class("Animal")
  1. Ontology resolves subclasses: {Dog, Cat}
  2. Union of CAS["Dog"].keys() + CAS["Cat"].keys()
```

The `OntologicalGraphDb` manages a `HashMap<ClassId, ContentAddressingSystem>` -- one CAS per defined class. Entity snapshots go into the CAS for their leaf class. The ontology itself is stored in a dedicated meta-CAS.

## Module Structure

```
src/ontology/
  mod.rs            -- Ontology struct, OntologyId, CAS persistence, re-exports
  class.rs          -- ClassId, ClassDefinition, class hierarchy
  property.rs       -- PropertyId, DataType, DataProperty, ObjectProperty, characteristics
  restriction.rs    -- ClassRestriction, Restriction enum
  inference.rs      -- InferenceEngine: hierarchy traversal, transitive/symmetric/inverse
  validation.rs     -- OntologyValidator, Violation, ViolationKind
  db.rs             -- OntologicalGraphDb: per-class CAS partitions + ontology-aware CRUD
```

## Design Decisions

1. **Per-class CAS partitions**: Each class gets its own `ContentAddressingSystem`. Entity snapshots are stored in the leaf class CAS.
2. **`OntologicalGraphDb` wrapper**: Wraps `TemporalGraphDb` and adds ontology-aware methods. Does NOT modify `graph.rs` -- composes it.
3. **Ontology stored in meta-CAS**: The `Ontology` schema is serialized to JSON and stored in a dedicated CAS, enabling ontology versioning.
4. **Lazy inference with ephemeral caching**: `InferenceEngine` computes superclass/subclass sets on demand, caches in memory.
5. **Opt-in validation**: Called explicitly via `OntologyValidator`.
6. **Leaf-class storage**: A Dog entity is stored in `CAS["Dog"]` only. Querying `Animal` resolves through ontology to find `{Dog, Cat, ...}` and unions their CAS contents.

## Implementation Phases

### Phase 1: `src/ontology/class.rs`
- `ClassId(String)` -- `Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash`
- `ClassDefinition` -- `id, super_classes: HashSet<ClassId>, label, comment, is_abstract`
- `From<&ClassId> for EntityType` and `From<&EntityType> for ClassId`

### Phase 2: `src/ontology/property.rs`
- `PropertyId(String)`, `DataType` enum
- `DataPropertyDefinition`, `ObjectPropertyDefinition`
- `PropertyCharacteristic`: Transitive, Symmetric, InverseOf, Functional, InverseFunctional
- `CardinalityConstraint`: min/max

### Phase 3: `src/ontology/restriction.rs`
- `ClassRestriction { on_class, restriction }`
- `Restriction` enum: AllValuesFrom, SomeValuesFrom, HasValue, cardinality variants

### Phase 4: `src/ontology/mod.rs`
- `Ontology` struct with builder methods
- CAS persistence: store/load
- Cycle detection, leaf_classes resolution

### Phase 5: `src/ontology/db.rs` -- Per-Class CAS Partition Layer
- `OntologicalGraphDb` wrapping `TemporalGraphDb`
- Per-class CAS partitions via `HashMap<ClassId, ContentAddressingSystem>`
- Ontology-aware entity CRUD, relationship delegation

### Phase 6: `src/ontology/inference.rs`
- Hierarchy traversal: all_superclasses, all_subclasses, is_subclass_of
- Property inheritance, transitive closure, symmetric/inverse inferences

### Phase 7: `src/ontology/validation.rs`
- ViolationKind enum, Violation struct
- Entity/relationship/full validation

### Phase 8: Wire into `src/lib.rs`
- Add `pub mod ontology;` and re-exports

## Verification

After each phase: `cargo fmt -- --check && cargo clippy -- -D warnings && cargo test`
