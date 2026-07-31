# Distributed Triplication (RF=3) — Design

**Date:** 2026-07-29
**Status:** Draft — pending review
**Repos:** `hologram-network` (distribution layer) + `hologram-storage` (storage seams)
**Author:** Ari (with Claude)

---

## 1. Summary

Support triplicating data (replication factor 3) across multiple nodes.

**`hologram-network` owns the entire distribution layer.** It is the crate where
every distributed capability converges — storage, query, and compute are all
implemented there (it already depends on `hologram-storage` for storage types and
on the compute crates `hologram` / `hologram-sandbox` / `hologram-vm`). So it
holds both the **distribution substrate** (cluster membership, placement, node
runtime, transport) and every **capability trait** (`DistributedBackend` now;
`DistributedQuery` / `DistributedCompute` / `DistributedIndex` later), plus their
implementations.

**`hologram-storage` stays a pure single-node storage library.** It never learns
what a node or a cluster is. Its distribution seam is the one it already exposes:
the byte-level **`AsyncBackend` trait**. `hologram-network`'s replicated store
*implements* `AsyncBackend`, so any `hologram-storage` structure parameterized
over a backend transparently triplicates when handed the replicated one. No
cluster concept leaks into storage. Storage-side work is therefore small and
storage-flavored: complete serde coverage, make the CAS/graph generic over a
backend, and expose a commit-log CDC hook.

This layering (corrected from an earlier draft that put the substrate in
`hologram-storage`) keeps concerns clean: **storage is storage; distribution is
network.** Storage triplication is the **tracer bullet** that proves the
substrate end-to-end; query/compute/index are documented as future capabilities
on the *same* substrate, with no implementation in this effort.

---

## 2. Current state (the honest gap)

`hologram-storage` today is a **single-node library**: a byte-oriented `Backend`
trait (`src/storage/backend.rs`) with `InMemoryBackend`, plus an `AsyncBackend`
variant added to bridge into `hologram-network`. No node/network/replication
concept exists here — correct, and it stays that way.

`hologram-network` already has real placement and a working
store→replicate→fetch flow, but its advertised "3x replication" is a
**single-process simulation, not a durable RF=3 system**. Verified findings:

| Piece | State |
|---|---|
| `HashRing` (consistent hashing, 128 vnodes, blake3) | ✅ real, well-tested; `get_replica_nodes` returns 3 distinct physical nodes |
| `BlobStore` (blake3 CAS, LRU, optional filesystem) | ✅ real; **persistence off by default**, no fsync/atomic-write, LRU can evict the last copy |
| `Transport` trait + in-memory `MessageBus` | ✅ real, tested |
| `IrohTransport` (QUIC) | ⚠️ compiled but **never instantiated**, feature-gated off, no tests |
| `ReplicationManager.store_replicated` | ⚠️ real fan-out, but **write quorum is effectively 1** — success = `!successful.is_empty()`; remote failures logged and ignored |
| Target selection | ⚠️ pure ring math; does **not** skip dead peers or fail over |
| Node receive→dispatch loop | ❌ exists **only in test files** (`spawn_message_loop`); a deployed node answers nothing |
| Anti-entropy | ⚠️ blind re-push to all; `ReplicaCheck`/`ReplicaCheckResponse` messages defined but **never sent/handled** |
| Read-repair | ⚠️ reader self-caches only; missing replicas stay missing |
| Hinted handoff | ❌ none |
| `CoordinatedSession` (distributed query) | ⚠️ client scatter/gather real; **no node handles `QueryRequest`** |
| `DistributedExecutor` (compute) | ⚠️ falls back to local; `Worker::handle_execute` never wired |
| RIS (relationship index) | ✅ real in-memory; CDC replication over an **intra-process channel** only |

Most consequential defect: **a write can report success with one durable copy.**
Most consequential *structural* gap: **there is no library-owned node runtime**,
which blocks storage, query, and compute alike — and is exactly why the substrate
belongs in `hologram-network`, at the convergence point for all three.

---

## 3. Goals / non-goals

### Goals
1. A **distribution substrate** (`Cluster`, `Membership`, `NodeRuntime`, shared
   types) in `hologram-network`, reusable by every distributed capability.
2. A **`DistributedBackend` capability + `ReplicatedStore`** in `hologram-network`
   for replicated put/get with an explicit consistency policy and a receipt that
   surfaces achieved durability.
3. `ReplicatedStore` **implements `hologram-storage`'s `AsyncBackend`**, so
   storage structures transparently triplicate when configured with it.
4. **Genuine durable RF=3**: real write quorum (default W=2 of 3), library-owned
   node runtime, liveness-aware placement, anti-entropy, hinted handoff,
   read-repair, durable local storage.
5. A **real-network path**: `IrohTransport` wired in and exercised by a
   socket-level integration test — not just the in-process bus.
6. **Storage-side seams** in `hologram-storage`: complete serde coverage, make
   CAS/graph generic over a backend, and a commit-log CDC hook — no cluster
   concepts.
7. The research is captured as **GitHub issues** (one epic per repo +
   children, cross-linked).

### Non-goals (explicitly deferred)
- **Distributed query / RIS / compute** implementations. The substrate is
  designed to admit them and they are sketched non-normatively (§9); nothing is
  built here.
- **Distributed consensus (Raft/Paxos).** Mutable HEAD pointers use
  single-writer-per-key via ring placement (§8); consensus is a deferred
  alternative.
- **Concurrent-writer conflict resolution** for HEAD pointers (LWW / fork-merge).
- **Rack/zone-aware placement, weighting, rebalancing** beyond the ring.
- **Rebalancing on node *join*** (migrating blobs to a newly-responsible ring
  node) — deferred to v2; anti-entropy converges eventually. Node *departure*
  re-replication **is** in scope (N6).
- **Erasure coding.** "Triplicate" means full-copy RF=3.

---

## 4. Architecture — substrate + capabilities (all in `hologram-network`)

```
   dependency direction:  hologram-network ──▶ hologram-storage
                          hologram-network ──▶ hologram / hologram-sandbox / hologram-vm (compute)

┌─ hologram-storage — PURE SINGLE-NODE STORAGE (stays clean) ──────────────────┐
│   Backend / AsyncBackend    ← the byte-level distribution SEAM (existing)     │
│   ContentAddressingSystem · TemporalGraphDb · OntologicalGraphDb              │
│   (made generic over a backend so a replicated one can be injected)           │
│   serde on wire types · commit-log CDC hook                                   │
│   knows NOTHING about nodes, clusters, or replication                         │
└───────────────────────────────────────▲──────────────────────────────────────┘
                                         │ implements AsyncBackend + uses storage types
┌────────────────────────────────────────┴──────────────────────────────────────┐
│ hologram-network — THE DISTRIBUTION LAYER                                       │
│                                                                                 │
│  SUBSTRATE (traits + types, reusable by every capability):                      │
│    trait Cluster     members() · placement(key, rf) · liveness()                │
│    trait Membership  join / leave / view                                        │
│    NodeRuntime       recv→dispatch loop (promoted out of tests)                 │
│    Transport         MessageBus (in-proc) ✅ | IrohTransport (QUIC) ← wire       │
│    HashRing (placement ✅) · Discovery (liveness ✅) · NodeId/ReplicaSet/Liveness │
│                                                                                 │
│  CAPABILITIES (traits + impls):                                                 │
│    trait DistributedBackend  → ReplicatedStore     ← BUILT NOW (RF=3)           │
│         └─ ReplicatedStore also : hologram_storage::AsyncBackend                │
│    trait DistributedQuery    → over CoordinatedSession   ── future (doc §9)      │
│    trait DistributedCompute  → over DistributedExecutor  ── future (doc §9)      │
│    trait DistributedIndex    → RIS                       ── future (doc §9)      │
└─────────────────────────────────────────────────────────────────────────────── ┘
```

Two fundamental capability patterns cover almost everything:
**replicate-with-quorum** (storage, certificate cache) and **scatter/gather**
(query, compute); RIS is a sharded index with CDC replication. Fixing the
substrate once — `NodeRuntime` + `Membership` + placement — unblocks all of them;
this effort exercises only the replicate-with-quorum path.

---

## 5. The seams and contracts

### 5.1 Storage seam (`hologram-storage`) — the existing `AsyncBackend`

`hologram-storage` already defines the byte-level seam. This is the *only*
storage-side abstraction distribution needs:

```rust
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
```

Storage-side changes are additive and cluster-free:
- **Backend-generic CAS/graph:** parameterize `ContentAddressingSystem` and the
  graph DBs over a backend so a replicated backend can be injected. Injecting one
  makes every snapshot/commit write triplicate transparently.
- **serde coverage:** ensure every type that crosses the wire (`EntitySnapshot`,
  `RelationshipSnapshot`, `CommitData`, `CommitOperation`, `ContentHash`,
  `EntityId`, …) derives serde.
- **Commit-log CDC hook:** a clean API to stream `CommitOperation`s to an external
  observer (used by anti-entropy triggering and, later, by RIS/index replication).

**Single source of truth (clarification).** Backend-generic means the CAS *fully
delegates* to the injected backend — **no shadow in-memory copy**. Behind
`ReplicatedStore` the durable store is `hologram-network`'s `BlobStore`, so
snapshot bytes exist in exactly one replicated copy set, never twice. Keys align
by construction: `ContentHash = blake3(bytes)` (storage) equals
`ContentId = blake3(bytes)` (network).

### 5.2 Substrate (`hologram-network`)

```rust
/// Stable node identity (32-byte Ed25519-derived PeerId).
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NodeId([u8; 32]);

#[derive(Clone, Serialize, Deserialize)]
pub struct NodeAddr(pub String);   // dialable address for join/bootstrap

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Liveness { Alive, Suspect, Dead }

#[derive(Clone, Serialize, Deserialize)]
pub struct ReplicaSet { pub key: ContentHash, pub nodes: Vec<NodeId> } // primary first

/// Cluster view + placement. Synchronous: local ring/discovery reads.
pub trait Cluster: Send + Sync {
    fn members(&self) -> Vec<NodeId>;
    fn placement(&self, key: &ContentHash, rf: u8) -> ReplicaSet; // up to rf LIVE nodes
    fn liveness(&self, node: &NodeId) -> Liveness;
    fn local_id(&self) -> NodeId;
}

#[async_trait]
pub trait Membership: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;
    async fn join(&self, seed: NodeAddr) -> Result<(), Self::Error>;
    async fn leave(&self) -> Result<(), Self::Error>;
}
```

`ContentHash` is imported from `hologram-storage` (already a dependency).

### 5.3 `DistributedBackend` capability (`hologram-network`)

```rust
#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum WritePolicy { One, Quorum, All, N(u8) }   // Default == Quorum (=2 of 3)

#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum ReadPolicy { One, Quorum, All }           // Default == One (immutable ⇒ safe)

#[derive(Clone, Serialize, Deserialize)]
pub struct WriteReceipt {
    pub key: ContentHash,
    pub achieved: u8,        // replicas that acked
    pub required: u8,        // policy threshold
    pub nodes: Vec<NodeId>,  // which replicas acked
}

#[async_trait]
pub trait DistributedBackend: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;
    async fn put(&self, value: &[u8], policy: WritePolicy) -> Result<WriteReceipt, Self::Error>;
    async fn get(&self, key: &ContentHash, policy: ReadPolicy) -> Result<Option<Vec<u8>>, Self::Error>;
    async fn locate(&self, key: &ContentHash) -> Result<ReplicaSet, Self::Error>;
    fn replication_factor(&self) -> u8;
}
```

A new error variant makes under-durable writes explicit:
`NotEnoughReplicas { achieved: u8, required: u8 }`.

### 5.4 The bridge: `ReplicatedStore : AsyncBackend`

`ReplicatedStore` implements **both** `DistributedBackend` (the rich,
policy-aware API) and `hologram_storage::AsyncBackend` (the byte-level seam):

```rust
#[async_trait]
impl hologram_storage::AsyncBackend for ReplicatedStore {
    type Error = NetworkError;
    async fn put(&self, key: &[u8], value: &[u8]) -> Result<(), NetworkError> {
        // key is ignored/validated: content-addressed ⇒ key == blake3(value).
        // Uses the store's default WritePolicy (Quorum). Drops the receipt.
        self.put_replicated(value, WritePolicy::default()).await.map(|_| ())
    }
    async fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, NetworkError> {
        self.get_replicated(&ContentHash::from_bytes(key), ReadPolicy::default()).await
    }
    // delete/exists/list_keys/size delegate to the replica set
}
```

Result: hand a backend-generic `OntologicalGraphDb` a `ReplicatedStore` and every
snapshot it writes is triplicated — with zero distribution code in
`hologram-storage`.

> **Revision (2026-07-31) — sync/async reconciliation.** Implementation of HS1
> surfaced that `ContentAddressingSystem` and the whole `TemporalGraphDb` are
> **synchronous**, while `ReplicatedStore` is **async** (`AsyncBackend`). Backing
> a sync CAS with an async store is impossible without making the entire graph
> async (a prohibitively large change). The reconciled design:
>
> - **Blob-level RF=3 with synchronous W=2 quorum** uses `ReplicatedStore`
>   directly (the network tracer bullet) — this is where `AsyncBackend`/quorum
>   live.
> - **Graph snapshots** are made *durable* by injecting a synchronous `Backend`
>   into the backend-generic CAS (HS1), and are *replicated eventually* by
>   `hologram-network` subscribing to the **HS3 commit-log CDC hook** and copying
>   the referenced CAS bytes — not by backing the sync CAS with an async store.
>
> So the "transparent async injection into the graph" framing above is superseded
> for the graph path: graph-data replication is CDC-driven and eventual;
> synchronous quorum stays at the blob level. HS1 becomes generic over the
> **sync `Backend`** trait (default `InMemoryBackend`).

---

## 6. Write & read paths (`ReplicatedStore`)

### 6.1 Write (`put`, default `WritePolicy::Quorum` = 2 of 3)
1. `hash = blake3(value)`.
2. `replicas = cluster.placement(hash, rf)` — **liveness-filtered**: skip `Dead`,
   walk clockwise to the next live node, so we target `rf` live holders when the
   cluster is large enough.
3. Fan out `StoreRequest` to all targets in parallel (a local write = one ack).
4. Return `Ok(WriteReceipt)` once `achieved >= W` within `REPLICATION_TIMEOUT`.
5. Else `Err(NotEnoughReplicas { achieved, required })`.
6. Any replica that did not ack is enqueued for anti-entropy; a `Dead` target
   gets a **hint** stored on the substitute for later handoff.

*Fixes vs. today:* real threshold accounting (not `>= 1`), a surfaced error,
liveness-aware targeting, durability on ack.

### 6.2 Read (`get`, default `ReadPolicy::One`)
1. `replicas = placement(hash, rf)` (plus `Discovery` hints).
2. Local-first, then replicas in ring order.
3. **Verify blake3** on every received copy; on mismatch reject and try the next
   (`HashMismatch`).
4. On a remote hit: cache locally (self-heal the reader) **and** schedule a
   read-repair push to any replica that answered `NotFound` — true replica-set
   healing, not just reader self-caching.

---

## 7. Node runtime, durability, anti-entropy (`hologram-network`)

### 7.1 `NodeRuntime` (the biggest structural fix)
Promote the recv→dispatch loop out of the test files into the library. It owns
the `Transport` and runs `loop { handle_message(transport.recv().await) }`, with
dispatch arms for `StoreRequest → StoreAck`, `ContentRequest → ContentData /
ContentNotFound`, `ReplicaCheck → ReplicaCheckResponse` (currently dead), and
`Hello` / `Heartbeat`. Before storing, it **verifies it is a ring replica for the
key** (today any node stores anything asked). Runs heartbeat + anti-entropy
timers; graceful start/stop. This same runtime later hosts the `QueryRequest` /
`ExecuteRequest` arms for the deferred capabilities — a second reason the
substrate lives here.

### 7.2 Durable local store
- **Persistence on by default** for real nodes (today in-memory unless a path is
  set).
- **Atomic writes:** temp + fsync + rename, or adopt an embedded KV (`redb` /
  `sled`) behind the existing `Backend` trait.
- **Replica-aware eviction:** LRU must never drop a blob below its replica target
  without ring coordination. Today eviction can silently delete the last copy,
  breaking RF=3.

### 7.3 Anti-entropy + hinted handoff
- **Anti-entropy:** wire `ReplicaCheck` / `ReplicaCheckResponse`. Periodically ask
  the other ring replicas "do you hold {id}?" (or a set-digest over a ring range
  at scale) and push only to those missing. Replaces blind re-push-to-all.
- **Hinted handoff:** if a target is `Dead` at write time, store a hint on a
  substitute and hand off when it returns — lets W=2 succeed without blocking on a
  dead node.

---

## 8. Consistency model

**Immutable CAS blobs are the easy 95%.** `key = blake3(value)` ⇒ the same key
always maps to identical bytes: no last-writer-wins, no vector clocks, no merge.
Triplication is purely a **durability + availability** problem, and any single
hash-verified copy is authoritative on read.

**Mutable HEAD pointers are the wrinkle.** `TemporalGraphDb` advances an entity's
`head_hash` (v0→v1→v2) and links commits via `parent_hash`.

**v1 decision — single-writer-per-key via ring placement.** The primary ring
replica for an entity owns its HEAD; updates route to that primary, which
triplicates both the immutable snapshot *and* the new HEAD through the same
quorum. Because the commit chain is a self-describing hash-linked DAG and HEAD has
one owner, **no distributed consensus is required**. Concurrent-writer conflict
resolution (LWW-by-timestamp or fork/merge) and Raft-style consensus are
explicitly deferred.

---

## 9. Future capabilities on this substrate (non-normative)

Documented so the substrate is proven to admit them; **no implementation here.**
All live in `hologram-network` alongside `DistributedBackend`, on the shared
substrate — which is precisely why the substrate belongs in `hologram-network`
(the convergence point for storage, query, and compute):

- **`DistributedQuery`** — scatter/gather. `CoordinatedSession` already splits
  `FiberBudget::partition(k)` across ring nodes and merges via `SessionComposer`;
  needs the `NodeRuntime` `QueryRequest` dispatch arm.
- **`DistributedCompute`** — task dispatch to workers over the same runtime.
  `DistributedExecutor` / `Worker::handle_execute` exist but fall back to local;
  they wrap the compute crates (`hologram` / `hologram-sandbox` / `hologram-vm`).
- **`DistributedIndex`** — the RIS, sharded by `RelationshipType`, CDC-replicated
  over the network transport (today intra-process channel only). Fed by the
  `hologram-storage` commit-log CDC hook (§5.1).
- **Certificate cache** — `PipelineCertificate` is content-addressed → a
  specialization of `DistributedBackend`.

---

## 10. Testing strategy

- **`hologram-storage`:** unit tests that a backend-generic CAS/graph works over
  an injected `AsyncBackend` (using an in-memory async backend), serde
  round-trips on wire types, and the commit-log CDC hook emits the expected
  `CommitOperation`s. Model-first conformance workflow: capability IDs in
  `model/ids.toml`, tagged scenarios under `features/suites/`, ID-named tests.
- **`hologram-network`:** an in-process fake `Cluster` for contract tests; quorum
  engine tests (W=2 succeeds with 1 of 3 down; W=3 fails; `NotEnoughReplicas`
  surfaced); anti-entropy convergence; replica-aware eviction; hinted handoff;
  `ReplicatedStore` used *as* an `AsyncBackend` behind a graph DB. End-to-end
  over `MessageBus` (write on A, read on B/C) **and** a socket-level test over
  `IrohTransport`.

---

## 11. Rollout / backward compatibility

- `hologram-storage` additions are additive and behind the `async` feature;
  making CAS/graph backend-generic preserves current constructors via a default
  in-memory backend. No cluster concepts enter the crate. Local-first users see
  nothing new.
- `hologram-network` changes are internal; new behavior (real quorum, runtime,
  durable store) replaces today's best-effort simulation. Default
  `WritePolicy::Quorum` changes the success semantics of `store_replicated` —
  callers relying on "succeeds with 1 copy" must opt into `WritePolicy::One`.

---

## 12. Open questions

1. Embedded KV for durable local storage: `redb` (leaning) vs `sled` vs fsync'd
   filesystem.
2. Backend-generic refactor scope: parameterize the graph DBs fully, or start
   with just `ContentAddressingSystem` and inject at the CAS layer?
3. Hint durability: are hinted-handoff hints themselves persisted, or best-effort
   in-memory until the target returns?

---

## 13. Sequencing — thin tracer bullet first

The two riskiest items are HS1 (backend-generic refactor) and N3 (`NodeRuntime`).
Prove RF=3 end-to-end before the harder pieces, so "triplicate a write, read it
back from all three" works early and everything after only hardens it.

- **Slice 1 — tracer bullet (raw-blob RF=3 over the in-memory bus):**
  HS2 → N1 → N2 → N3 → N4. Milestone: `DistributedBackend.put` triplicates a raw
  blob at W=2 and all three replicas serve it back over `MessageBus`, driven by a
  library-owned runtime (no test-only harness).
- **Slice 2 — harden:** N5 (read-repair), N6 (anti-entropy + hinted handoff),
  N7 (durable local store).
- **Slice 3 — integrate + real network:** HS1 + HS3 (backend-generic CAS + CDC),
  N8 (`ReplicatedStore : AsyncBackend`, Iroh wiring, socket-level test) — where
  graph snapshots, not just raw blobs, triplicate transparently.

N9 (future-capabilities note) can land any time. Cross-cutting decisions folded
into the issues below: membership trust model + mandatory message signing (N3/N8),
config surface for RF/W/timeouts/persistence (N4/N7), bounded hint queue and
observability metrics (N4/N6/N7), storage conformance IDs (HS1–HS3), and a
pre-flight to retire the stale `externals/network/` copy (Epic B).

## 14. Issue breakdown

Two epics, one per repo, created after this spec is approved. The
`hologram-network` epic is blocked by the `hologram-storage` seams. Full bodies
below.

### Epic A — `hologram-storage`: "Storage seams for distribution"

> **Epic: Storage seams for distribution**
>
> Expose the minimal, cluster-free seams `hologram-network` needs to triplicate
> storage: a backend-generic CAS/graph (so a replicated `AsyncBackend` can be
> injected), complete serde coverage on wire types, and a commit-log CDC hook.
> No node/cluster/replication concepts enter this crate. All additive, behind the
> `async` feature.
> See `docs/superpowers/specs/2026-07-29-distributed-triplication-design.md`.
>
> Children: HS1, HS2, HS3.

- **HS1 — Backend-generic CAS/graph.** Parameterize `ContentAddressingSystem`
  (and, per open question 2, the graph DBs) over a backend, defaulting to the
  in-memory backend so current constructors are unchanged. Injecting an
  `AsyncBackend` routes all CAS writes through it. Tests over an in-memory async
  backend.
- **HS2 — serde coverage.** Audit and complete `Serialize`/`Deserialize` on every
  type that crosses the wire (`EntitySnapshot`, `RelationshipSnapshot`,
  `CommitData`, `CommitOperation`, `ContentHash`, `EntityId`, …). Round-trip
  tests.
- **HS3 — Commit-log CDC hook.** A clean API to stream `CommitOperation`s to an
  external observer (used by anti-entropy triggering and future RIS/index
  replication). Tests that mutations emit the expected operations.

### Epic B — `hologram-network`: "Distributed layer: substrate + durable RF=3 storage"

> **Epic: Distributed layer — substrate + durable RF=3 storage**
>
> Introduce the distribution substrate (cluster membership, placement, node
> runtime) and the first capability on it, `DistributedBackend` → `ReplicatedStore`,
> turning today's single-process simulation into genuine durable RF=3.
> `ReplicatedStore` also implements `hologram-storage`'s `AsyncBackend` so storage
> transparently triplicates. Substrate and all future capabilities (query,
> compute, index) live here — this is the convergence point for distribution.
> **Blocked by** hologram-storage HS1 + HS2.
> See hologram-storage `docs/superpowers/specs/2026-07-29-distributed-triplication-design.md`.
>
> Children: N1–N9.

- **N1 — Substrate traits + types.** `Cluster`, `Membership`, `NodeId`,
  `ReplicaSet`, `Liveness`, `NodeAddr` (+ serde) per §5.2.
- **N2 — `Cluster` / `Membership` impl.** Over `HashRing` (placement) +
  `Discovery` (liveness/membership); liveness-filtered placement returns up to
  `rf` live nodes.
- **N3 — `NodeRuntime`.** Promote the recv→dispatch loop out of tests (§7.1):
  dispatch arms, ring-replica ownership check before storing, graceful
  start/stop, heartbeat + anti-entropy timers.
- **N4 — `DistributedBackend` + quorum write engine.** Trait + `ReplicatedStore`
  with configurable W (default `Quorum`=2/3), real achieved-count accounting,
  `NotEnoughReplicas`, liveness-aware targets, hint enqueue for dead targets.
- **N5 — Read path + read-repair.** Honor `ReadPolicy`; blake3-verify each copy;
  on remote hit self-cache **and** push to replicas that returned `NotFound`.
- **N6 — Anti-entropy + hinted handoff.** Wire `ReplicaCheck` /
  `ReplicaCheckResponse` for measured repair; hinted handoff with handoff-on-return.
- **N7 — Durable local store.** Persistence on by default; atomic write
  (temp+fsync+rename) or embedded KV behind `Backend`; replica-aware eviction that
  never drops a blob below its replica target.
- **N8 — `ReplicatedStore : AsyncBackend` + Iroh.** Implement
  `hologram_storage::AsyncBackend` for `ReplicatedStore` (§5.4); wire
  `IrohTransport` with a real receive loop; socket-level integration test that
  triplicates a write across 3 endpoints and reads it back from each; e2e quorum
  tests over `MessageBus`.
- **N9 — Future-capabilities design note.** Non-normative doc (§9) sketching
  `DistributedQuery` / `DistributedCompute` / `DistributedIndex` on the shared
  substrate. No code.
