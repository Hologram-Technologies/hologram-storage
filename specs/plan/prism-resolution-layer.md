# Integrating Prism Query Layer into `hologram-network`

## Context

`hologram-network` (`../hologram-network`) already exists as a P2P networking crate with:
- **Identity**: Ed25519 keypairs, peer IDs, signed certificates
- **Storage**: `BlobStore` (blake3 content-addressed, LRU eviction, filesystem persistence), `ContentId`, `HashRing`, `ReplicationManager`
- **P2P**: Transport trait with in-memory and Iroh QUIC backends, peer discovery, node management
- **Compute**: Distributed graph execution — can delegate to `hologram-sandbox`, the `hologram` compute layer, or `hologram-vm`

It currently depends on `hologram` and `hologram-sandbox` — **not on `hologram-storage`**.

The question: can `hologram-storage`'s Prism `ConstrainedQuery` / `PipelineSession` layer be exposed at the network level by adding `hologram-storage` as a dependency of `hologram-network`, scaling large queries across multiple nodes?

This is a design exploration — **no implementation requested** (except the items the user has explicitly asked to include in this plan).

---

## Short Answer

**Yes — and the existing `hologram-network` architecture is already halfway there.** The Prism lease partition identity (PL_1/PL_2) *is* a sharding model. `hologram-network` already has consistent hashing, replication, and tokio. What's missing is the Prism query algebra and an `AsyncBackend` bridge.

---

## What Already Exists in `hologram-network`

| Component | Status | Notes |
|---|---|---|
| `BlobStore` | ✅ blake3, LRU, filesystem | More capable than `hologram-storage`'s `ContentAddressingSystem` |
| `HashRing` | ✅ consistent hashing | Natural shard routing for ClassId → shard index |
| `ReplicationManager` | ✅ 3x replication | Entity shard replication |
| Transport trait + Iroh QUIC | ✅ async P2P | Wire transport for query messages |
| `tokio` | ✅ already in Cargo.toml | No new async runtime needed |
| `async-trait` | ✅ already in Cargo.toml | `AsyncBackend` trait can use this pattern |
| `parking_lot` | ✅ already in Cargo.toml | Fast mutex for sync→async adapter |

## What `hologram-storage` Provides That `hologram-network` Needs

| Type | Already serde? | Role in distributed queries |
|---|---|---|
| `BindingSet` | ✅ | Result payload — wire-ready |
| `BindingValue` | ✅ | Bound fiber values — wire-ready |
| `FiberId` | ✅ | Stable fiber identifiers — wire-ready |
| `EntityId` / `ContentHash` | ✅ | Added in this session |
| `PipelineCertificate` | ✅ | Attestation proof — content-addressed, verifiable anywhere |
| `Resolver: Send + Sync` | — | Abstraction boundary for remote calls |
| `FiberBudget::partition(k)` | — | PL_1/PL_2 sharding primitive |
| `SessionComposer::compose()` | — | SR-8 merge operator |

## blake3 Migration in `hologram-storage`

**Implement with blake3 directly — no SHA-256 implementation.** This aligns `hologram-storage` with the UOR ontology (Amendment 43) and `hologram-network`'s `ContentId`.

### Files Changed

| File | Change |
|---|---|
| `Cargo.toml` | Replace `sha2` dep with `blake3` |
| `src/storage/content.rs` | `ContentAddressingSystem::hash_content` — `Sha256::new()` → `blake3::hash()` |
| `src/storage/content.rs` | `ContentHash` doc comment — update to "blake3 content hash" |
| `src/graph/entity.rs` | No change — `compute_entity_id` calls `ContentAddressingSystem::hash_content`, picks up blake3 automatically |

### Change in `src/storage/content.rs`

```rust
// Before (SHA-256)
pub fn hash_content(content: &[u8]) -> ContentHash {
    let mut hasher = Sha256::new();
    hasher.update(content);
    let result = hasher.finalize();
    ContentHash(result.into())
}

// After (blake3)
pub fn hash_content(content: &[u8]) -> ContentHash {
    let hash = blake3::hash(content);
    ContentHash(*hash.as_bytes())
}
```

`ContentHash` remains `[u8; 32]` — the struct shape is unchanged. All callers are unaffected. `EntityId` (which wraps `ContentHash`) inherits the blake3 hash automatically.

### Why This Matters for Prism Distribution

After migration:
- `EntityId` bytes are blake3 hashes → same address space as `ContentId`
- `EntityId::as_hash().as_bytes()[..8]` can serve as a ring position directly
- `PipelineCertificate` hashes (query + bindings → `ContentHash`) are also blake3 → storable and routable in `hologram-network`'s `BlobStore` without conversion

---

## Serde Adds Needed in `hologram-storage` (7 types, one line each)

| File | Type | Change |
|---|---|---|
| `src/ontology/pipeline.rs` | `QueryConstraint` | add `Serialize, Deserialize` |
| `src/ontology/pipeline.rs` | `ConstrainedQuery` | add `Serialize, Deserialize` |
| `src/ontology/pipeline.rs` | `PipelineStage` | add `Serialize, Deserialize` |
| `src/ontology/pipeline.rs` | `PipelineResult` | add `Serialize, Deserialize` |
| `src/ontology/fiber.rs` | `FiberBudget` | add `Serialize, Deserialize` |
| `src/ontology/session.rs` | `ComposedResult` | add `Serialize, Deserialize` |
| `src/graph/traversal.rs` | `Direction` | add `Serialize, Deserialize` |

---

## Storage Integration: `hologram-storage` as a Dependency

### Dependency Direction

`hologram-network` adds `hologram-storage` as a dependency — **hologram-storage does not change**, `hologram-network` gains access to the Prism layer:

```
hologram-network  ──depends on──▶  hologram-storage
                                   (Backend trait + KvStorage + ContextDatabase
                                    + OntologicalGraphDb + full Prism layer)
```

### All Three Storage Tiers Exposed by `hologram-storage`

`hologram-storage`'s `lib.rs` already exports all three layers:

| Tier | Types exported | Role in hologram-network |
|---|---|---|
| **Blob** | `ContentAddressingSystem`, `ContentHash`, `BlobStorage` | Entity snapshot store, `PipelineCertificate` persistence |
| **Key-Value** | `Backend`, `KvStorage`, `ContextDatabase`, `InMemoryBackend` | RIS relationship indexes, shard metadata |
| **Ontological Graph** | `OntologicalGraphDb`, `TemporalGraphDb`, Ontology, full Prism layer | Entity shard runtime, query execution |

### `HashRing` and the UOR Address Space

`HashRing` is NOT a competing addressing model — it IS built on the UOR address space:

- `ContentId::ring_position()` takes the first 8 bytes of a blake3 hash as `u64` — the content's native position on the ring
- `HashRing::get_replica_nodes(content_id)` starts from that position and walks clockwise to find responsible peers
- Virtual node positions (`vnode_position(peer_id, vnode_index)`) are also blake3-derived from `PeerId`

`HashRing` is a **peer membership overlay** on the blake3 address space: it maps addresses → peers. The UOR addressing model provides the key space; the ring provides the routing table over that space.

For Prism shard routing: once `EntityId` is blake3-based (see migration below), entity addresses ARE ring positions — no secondary hashing required. A `ClassId` string → blake3 → ring position → responsible shard peers, directly via `HashRing::get_replica_nodes`.

**`HashRing` stays.** It solves peer assignment, which is distinct from content identity. The UOR address space is the coordinate; `HashRing` is the peer index over it.

### `hologram-network`'s Own `BlobStore` Is NOT Replaced

`hologram-network`'s `BlobStore` (blake3, LRU, filesystem, `parking_lot::RwLock`) is already **more capable** than `hologram-storage`'s `ContentAddressingSystem` (SHA-256 today → blake3 after migration, no LRU, no filesystem, `HashMap`). They serve different roles:

| | `hologram-network` `BlobStore` | `hologram-storage` `ContentAddressingSystem` |
|---|---|---|
| Hash algorithm | blake3 (UOR Amendment 43) | **blake3** (migrated — see below) |
| Eviction | LRU with configurable target | None |
| Persistence | Filesystem optional | In-memory only |
| Concurrency | `parking_lot::RwLock` (readers in parallel) | `&mut self` (exclusive) |

`BlobStore` handles P2P blob caching and replication. `ContentAddressingSystem` backs the entity snapshot store within `OntologicalGraphDb`. Both remain in place, both on blake3 after migration.

---

## `AsyncBackend` Trait — **Included in This Plan**

`Backend::put` takes `&mut self` — synchronous, single-writer. `hologram-network` runs async request handlers under tokio. The bridge: an `AsyncBackend` trait with interior mutability.

### What Goes Into `hologram-storage`

```rust
// src/storage/backend.rs

use async_trait::async_trait;

/// Async variant of `Backend` for use in tokio async contexts.
/// Takes `&self` to allow `Arc`-shared access across tasks.
#[async_trait]
pub trait AsyncBackend: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Self::Error>;
    async fn put(&self, key: &[u8], value: &[u8]) -> Result<(), Self::Error>;
    async fn delete(&self, key: &[u8]) -> Result<bool, Self::Error>;
    async fn exists(&self, key: &[u8]) -> Result<bool, Self::Error>;
    async fn list_keys(&self) -> Result<Vec<Vec<u8>>, Self::Error>;
    async fn size(&self) -> Result<u64, Self::Error>;
}

/// Adapter: wraps any `Backend` in `Arc<tokio::sync::Mutex<B>>`
/// to implement `AsyncBackend`.
pub struct SyncBackendAdapter<B: Backend> {
    inner: Arc<tokio::sync::Mutex<B>>,
}

impl<B: Backend> SyncBackendAdapter<B> {
    pub fn new(backend: B) -> Self {
        Self { inner: Arc::new(tokio::sync::Mutex::new(backend)) }
    }
}

#[async_trait]
impl<B: Backend + 'static> AsyncBackend for SyncBackendAdapter<B> {
    type Error = StorageError;

    async fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, StorageError> {
        let guard = self.inner.lock().await;
        guard.get(key).map_err(|e| StorageError::backend(e))
    }
    // ... put, delete, exists, list_keys, size
}
```

`async-trait` is already a dependency of `hologram-network`; it becomes an optional dependency of `hologram-storage` behind an `async` feature flag:

```toml
# hologram-storage/Cargo.toml
[features]
async = ["dep:async-trait", "dep:tokio"]

[dependencies]
async-trait = { version = "0.1", optional = true }
tokio       = { version = "1", features = ["sync"], optional = true }
```

`hologram-network` activates it:

```toml
# hologram-network/Cargo.toml
hologram-storage = { path = "../hologram-storage", features = ["async"] }
```

### Why `&self` (not `&mut self`) on `AsyncBackend`

The synchronous `Backend` uses `&mut self` because it has no interior mutability — single-caller, safe. `AsyncBackend` uses `&self` because:
1. Async handlers run concurrently and share `Arc<dyn AsyncBackend>` — exclusive `&mut self` can't work across `.await` points
2. The implementation (`SyncBackendAdapter`) wraps in `tokio::sync::Mutex` providing the interior mutability

---

## Distributed Query Architecture

### Query Coordinator Flow

```
ConstrainedQuery
      │
      ▼
  FiberBudget::partition(k)   ← PL_1 conserved, PL_2 disjoint
      │                         (k = number of shards via HashRing)
   [sub-budget 0] [sub-budget 1] ... [sub-budget k-1]
      │                │                    │
 RemoteResolver   RemoteResolver       RemoteResolver
   (shard 0)       (shard 1)           (shard k-1)
      │                │                    │
  PipelineResult  PipelineResult       PipelineResult
      └────────────────┴────────────────────┘
                       │
               SessionComposer::compose()   ← SR-8 tower consistency
                       │
               ComposedResult (+ optional PipelineCertificate)
```

### Shard Assignment via `HashRing`

`hologram-network` already has `HashRing` for consistent hashing. Class-based routing: each shard owns a subset of `ClassId` partitions. `ContentId::ring_position()` (already defined in hologram-network) can hash a `ClassId`'s string representation to determine which shard owns it — no new data model changes required in `hologram-storage`.

### `CoordinatedSession` in `hologram-network`

```
// hologram-network/src/query/coordinator.rs

struct CoordinatedSession {
    registry: ResolverRegistry,   // from hologram-storage
    query: ConstrainedQuery,      // from hologram-storage
    budget: FiberBudget,          // from hologram-storage
    bindings: BindingSet,         // from hologram-storage
}

impl CoordinatedSession {
    // Mirror of PipelineSession::run() but dispatches via registry
    // instead of calling local db methods.
    async fn run(mut self) -> Result<PipelineResult, StorageError>
}
```

Dispatches via `registry.resolve(...)` at the Resolving stage instead of calling local db methods directly.

### `RemoteResolver` — The Key Abstraction

`Resolver::resolve` is `Send + Sync` and `Vec<EntityId>` is serializable. A `RemoteResolver` ignores `&OntologicalGraphDb` and makes a network call instead:

```
// conceptual
struct RemoteResolver { endpoint: Url, transport: Arc<dyn Transport> }

impl Resolver for RemoteResolver {
    fn can_resolve(&self, _: &QueryConstraint) -> bool { true }
    fn resolve(&self, constraint, _db, bindings) -> Result<Vec<EntityId>, StorageError> {
        // serialize (constraint, bindings) → bytes via serde
        // send via hologram-network's Transport trait
        // deserialize Vec<EntityId> from response
    }
}
```

---

## Crossing the Shard Boundary: Relationship Index Service (RIS)

`QueryConstraint::RelatedTo` crosses shard boundaries (entity A on shard-1, entity B on shard-2).

### Key Structural Insight

From `src/graph/db.rs`, relationship indexes are structurally separate from entity snapshots:

```
outgoing_index: KvStorage<EntityId, Vec<RelationshipId>>
incoming_index: KvStorage<EntityId, Vec<RelationshipId>>
relationships:  ContextDatabase<RelationshipId, Relationship>
```

Relationship records contain only `source: EntityId`, `target: EntityId`, `relationship_type` — no entity snapshot data. The RIS never needs entity content.

### Dedicated Relationship Index Service (RIS)

A standalone service backed by the same `KvStorage` + `ContextDatabase` types from `hologram-storage`, with entity fields stripped out. Answers: *"which EntityIds connect to this target via this relationship type and direction?"*

Pre-filtering: the `bindings: &BindingSet` parameter on `Resolver::resolve` carries the already-grounded class candidates (from the prior OfClass stage). The `RelationshipIndexResolver` passes these to the RIS — the RIS checks only those EntityIds, not the entire index. O(candidates), not O(all relationships).

### RIS Write Path — Commit Log CDC

`CommitOperation` in `src/graph/temporal.rs` already records `CreateRelationship`/`DeleteRelationship`. The RIS subscribes to entity shards' commit logs and processes only relationship events. Entity creates/updates are ignored.

| Property | Status |
|---|---|
| No entity data copied to RIS | ✅ — EntityId is opaque ContentHash |
| Progressive narrowing | ✅ — bindings pass candidate set |
| Eventual consistency | ✅ — commit log CDC |
| SR-8 consistency | ✅ — SessionComposer merge |
| Horizontally scalable | ✅ — shard RIS by RelationshipType |

---

## Serialization: rkyv + serde Together

Both coexist at different layers — nothing changes for rkyv:

```
Network wire   │  serde → JSON / bincode        │  ← ConstrainedQuery, PipelineResult, BindingSet
Type → bytes   │  serde_json / rkyv::to_bytes   │  ← EntitySnapshot in CAS
Byte codec     │  RkyvStrategy / NativeCompress  │  ← codec/ layer, type-agnostic
Backend        │  InMemoryBackend / (future) RDB │  ← Backend trait: put(&[u8], &[u8])
```

`RkyvStrategy::serialize` takes `&[u8]` — it wraps opaque bytes, doesn't care how they were produced. rkyv stays for local storage; serde for network transport. Both can be derived on the same type.

---

## Does This Break Local-First?

**No.** `PipelineSession` does not use `ResolverRegistry` — it calls `self.db.methods()` directly. Two distinct types:

| Mode | Type | Database | Registry |
|---|---|---|---|
| Local | `PipelineSession<'a>` (existing, `hologram-storage`) | `&OntologicalGraphDb` | None |
| Distributed | `CoordinatedSession` (new, `hologram-network`) | None | `ResolverRegistry` with remote resolvers |

No breaking changes to `hologram-storage`.

---

## What `hologram-network` Needs (Addition to `hologram-network`)

```
hologram-network/src/
├── query/
│   ├── mod.rs
│   ├── coordinator.rs      — CoordinatedSession (async PipelineSession analog)
│   ├── resolver/
│   │   ├── entity.rs       — RemoteEntityResolver (OfClass, HasProperty)
│   │   └── relationship.rs — RelationshipIndexResolver (RelatedTo → RIS)
│   └── replication.rs      — commit log subscriber → RIS write path
└── storage/
    └── ris.rs              — Relationship Index Service (backed by KvStorage + ContextDatabase)
```

Plus `hologram-storage` added to `Cargo.toml`:
```toml
hologram-storage = { path = "../hologram-storage", features = ["async"] }
```

## What `hologram-storage` Needs

1. **blake3 migration** — replace `sha2` with `blake3` in `Cargo.toml` + `src/storage/content.rs`
2. **7 serde derive adds** (listed above)
3. **`AsyncBackend` trait + `SyncBackendAdapter`** in `src/storage/backend.rs` behind `async` feature
4. **`async` feature in `Cargo.toml`** (deps: `async-trait`, `tokio/sync`)
5. **(Future, separate)** Durable `Backend` implementation (RocksDB/sled) behind a feature flag — not required for the Prism integration itself, needed for production shard durability

---

## `PipelineCertificate` at Network Scale

Content-addressed (same query + context + bindings → same hash), serde-ready. A coordinator-issued certificate:
- Can be cached in any node's `BlobStore` and verified without re-running the query
- Short-circuits repeated identical queries (hash match = already resolved)
- Sent to clients as a compact resolution proof

Effectively a **distributed query cache** backed by CAS deduplication.

---

## Verdict

Local-first preserved — `PipelineSession` unchanged. `hologram-network` gains a parallel distributed path by depending on `hologram-storage`:

**`hologram-storage` changes:**
- blake3 migration (replace `sha2`, 2-line change in `content.rs`) — implemented directly, no SHA-256 interim
- 7 serde derive adds on Prism/query types
- `AsyncBackend` trait + `SyncBackendAdapter` behind `async` feature flag

**`hologram-network` additions:**
- `hologram-storage` dependency (with `async` feature)
- `query/` module: `CoordinatedSession`, `RemoteResolver`, `RelationshipIndexResolver`, RIS, commit log replication

**Already in place:**
- `HashRing` → shard routing over the UOR (blake3) address space
- `SessionComposer` → SR-8 consistent merge
- `Transport` trait → wire transport for query messages
- `tokio` + `async-trait` → async runtime

No architectural rework of either crate. No new crate needed.
