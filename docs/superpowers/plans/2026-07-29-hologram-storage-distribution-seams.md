# hologram-storage Distribution Seams (HS2 + HS3) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add the two additive, cluster-free storage seams that `hologram-network` needs to triplicate data — complete serde coverage on the live graph records (HS2) and a commit-log subscription hook (HS3) — with no distribution concepts entering this crate.

**Architecture:** Both changes are additive to the existing single-node crate. HS2 adds three `#[derive]` lines so the mutable HEAD records serialize like the immutable snapshots already do. HS3 adds a `std::sync::mpsc` fan-out inside the single commit choke point (`TemporalGraphDb::create_commit`), exposed through a `subscribe_commits()` method that returns a `Receiver<CommitEvent>`. Neither touches `Backend`, the Prism layer, or the ontology layer.

**Tech Stack:** Rust (edition 2024, MSRV 1.89), `serde` + `serde_json` (already non-optional deps), `std::sync::mpsc` (std, no new dep), blake3 CAS, and the repo's model-first BDD conformance workflow (`model/*.toml` + `features/suites/*.feature` + ID-named tests, gated by `just vv`).

## Global Constraints

- **Rust edition 2024, MSRV 1.89.** No new crate dependencies (std `mpsc` only).
- **No node/cluster/replication concepts** may enter this crate (design spec §5.1). These seams are byte- and event-level only.
- **Each new capability is registered in lockstep across four places**, or a gate fails: `[[id]]` in `model/ids.toml`, a matching `[[claim]]` in `model/ledger.toml` (identical `id` and `level`, `feature = <suite>`), a `@<ID> @<level>` tagged `Scenario:` (≥1 step) in `features/suites/<suite>.feature`, and a `#[test] fn` whose name ends in the lowercased slug (e.g. `hs_16`). After editing the TOMLs, run `just model-write` to regenerate `CONFORMANCE.md` (a stale file fails `just model`).
- **Suite = `graph`** for both capabilities (the types live in the graph layer); scenarios go in `features/suites/graph.feature`.
- **Audit gate:** the words `TODO`, `FIXME`, `unimplemented!`, and the phrase "for now" are banned in `src/`, `crates/`, `xtask/`, and `*.md`. Keep all code comments and this plan free of them.
- **Acceptance gate:** `just vv` (runs `fmt-check`, `model`, `lint` = `clippy -D warnings`, `test`, `features`, `bdd`) must pass before every commit that closes a task.

---

## File Structure

- **Modify** `src/graph/relationship.rs` — add `Serialize, Deserialize` to `RelationshipId` (`:11`) and `Relationship` (`:59`).
- **Modify** `src/graph/entity.rs` — add `Serialize, Deserialize` to `Entity` (`:71`).
- **Modify** `src/graph/temporal.rs` — add the `CommitEvent` type and a `ContentHash` import.
- **Modify** `src/graph/db.rs` — add a `commit_subscribers` field, initialize it in `with_clock`, add `subscribe_commits()`, fire events inside `create_commit`, and import `CommitEvent`. The two ID-named conformance tests live in a new `#[cfg(test)] mod distribution_seam_tests` at the end of this file.
- **Modify** `src/lib.rs` — re-export `CommitEvent` (`:14`).
- **Modify** `model/ids.toml`, `model/ledger.toml`, `features/suites/graph.feature` — register `HS-16` and `HS-17`.
- **Regenerate** `CONFORMANCE.md` via `just model-write`.

---

## Task 0: Create the implementation branch

**Files:** none (git only).

- [ ] **Step 1: Branch off main**

The working tree is on `main` (the default branch). Create a feature branch so nothing lands on `main` directly.

Run:
```bash
cd /Users/auser/work/uor/hologram/hologram-storage
git checkout main && git pull --ff-only
git checkout -b feat/distribution-seams
```
Expected: `Switched to a new branch 'feat/distribution-seams'`.

---

## Task 1: HS2 — serde on the live graph records

Make `RelationshipId`, `Relationship`, and `Entity` serialize/deserialize losslessly (the immutable snapshots `EntitySnapshot`/`RelationshipSnapshot` already do). `RelationshipId` must gain serde before `Relationship`, because `Relationship` contains a `RelationshipId` field.

**Files:**
- Test: `src/graph/db.rs` (new `#[cfg(test)] mod distribution_seam_tests`)
- Modify: `src/graph/relationship.rs:11`, `src/graph/relationship.rs:59`, `src/graph/entity.rs:71`
- Modify: `model/ids.toml`, `model/ledger.toml`, `features/suites/graph.feature`

**Interfaces:**
- Consumes: `TemporalGraphDb::new`, `create_entity`, `create_relationship`, `get_entity(&self, &EntityId) -> Result<Option<&Entity>, _>`, `get_relationship(&self, &RelationshipId) -> Result<Option<&Relationship>, _>` (all existing).
- Produces: `Entity: Serialize + Deserialize`, `Relationship: Serialize + Deserialize`, `RelationshipId: Serialize + Deserialize`.

- [ ] **Step 1: Write the failing test**

Append to the end of `src/graph/db.rs`:

```rust
#[cfg(test)]
mod distribution_seam_tests {
    use super::*;

    #[test]
    fn live_records_serialize_losslessly_hs_16() {
        let mut graph = TemporalGraphDb::new();
        let a = graph
            .create_entity(EntityType::new("Person"), HashMap::new(), "bdd", "a")
            .unwrap();
        let b = graph
            .create_entity(EntityType::new("Person"), HashMap::new(), "bdd", "b")
            .unwrap();
        let rel_id = graph
            .create_relationship(
                RelationshipType::new("KNOWS"),
                a.clone(),
                b.clone(),
                HashMap::new(),
                "default",
                "bdd",
                "a knows b",
            )
            .unwrap();

        // Entity round-trips losslessly.
        let entity = graph.get_entity(&a).unwrap().expect("entity exists");
        let entity_bytes = serde_json::to_vec(entity).unwrap();
        let entity_back: Entity = serde_json::from_slice(&entity_bytes).unwrap();
        assert_eq!(entity_back.id, entity.id);
        assert_eq!(serde_json::to_vec(&entity_back).unwrap(), entity_bytes);

        // RelationshipId round-trips losslessly.
        let rid_bytes = serde_json::to_vec(&rel_id).unwrap();
        let rid_back: RelationshipId = serde_json::from_slice(&rid_bytes).unwrap();
        assert_eq!(rid_back.as_hash(), rel_id.as_hash());

        // Relationship round-trips losslessly.
        let rel = graph.get_relationship(&rel_id).unwrap().expect("relationship exists");
        let rel_bytes = serde_json::to_vec(rel).unwrap();
        let rel_back: Relationship = serde_json::from_slice(&rel_bytes).unwrap();
        assert_eq!(rel_back.source, rel.source);
        assert_eq!(rel_back.target, rel.target);
        assert_eq!(serde_json::to_vec(&rel_back).unwrap(), rel_bytes);
    }
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --lib live_records_serialize_losslessly_hs_16`
Expected: FAIL — compile error, `Entity`/`RelationshipId`/`Relationship` do not implement `Serialize`/`Deserialize` (e.g. "the trait bound `Entity: Serialize` is not satisfied").

- [ ] **Step 3: Add the serde derives**

In `src/graph/relationship.rs`, change line 11 from:
```rust
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct RelationshipId(ContentHash);
```
to:
```rust
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RelationshipId(ContentHash);
```

In `src/graph/relationship.rs`, change line 59 from:
```rust
#[derive(Debug, Clone)]
pub struct Relationship {
```
to:
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Relationship {
```

In `src/graph/entity.rs`, change line 71 from:
```rust
#[derive(Debug, Clone)]
pub struct Entity {
```
to:
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entity {
```

(`serde::{Deserialize, Serialize}` is already imported in both files at `relationship.rs:4` and via `entity.rs`'s existing derives; no new `use` is needed.)

- [ ] **Step 4: Run the test to verify it passes**

Run: `cargo test --lib live_records_serialize_losslessly_hs_16`
Expected: PASS.

- [ ] **Step 5: Register the HS-16 capability**

Append to `model/ids.toml`:
```toml

[[id]]
id = "HS-16"
level = "build"
suite = "graph"
statement = "Live graph records and identifiers serialize and deserialize losslessly."
```

Append to `model/ledger.toml`:
```toml

[[claim]]
id = "HS-16"
level = "build"
feature = "graph"
statement = "Live graph records and identifiers serialize and deserialize losslessly."
```

Append to `features/suites/graph.feature`:
```gherkin

  @HS-16 @build
  Scenario: Live graph records and identifiers serialize and deserialize losslessly
    Given a temporal graph contains a relationship between two entities
    When the live entity and relationship records are serialized and deserialized
    Then the decoded records match the originals
```

Regenerate the conformance doc:
Run: `just model-write`
Expected: `CONFORMANCE.md` is rewritten (it now lists HS-16); command exits 0.

- [ ] **Step 6: Run the full gate**

Run: `just vv`
Expected: PASS — ending in "vv: the acceptance gate passed".

- [ ] **Step 7: Commit**

```bash
git add src/graph/relationship.rs src/graph/entity.rs src/graph/db.rs \
        model/ids.toml model/ledger.toml features/suites/graph.feature CONFORMANCE.md
git commit -m "feat(graph): serde on live Entity/Relationship/RelationshipId (HS-16)"
```

---

## Task 2: HS3 — commit-log subscription hook

Add a `CommitEvent` and let callers `subscribe_commits()` to receive one event per commit. Every mutation funnels through `TemporalGraphDb::create_commit` (`db.rs:761`), which is the single place events fire. Idempotent creates return early without committing, so they publish nothing.

**Files:**
- Test: `src/graph/db.rs` (same `distribution_seam_tests` module)
- Modify: `src/graph/temporal.rs` (add `CommitEvent` + `ContentHash` import)
- Modify: `src/graph/db.rs` (field, constructor, `subscribe_commits`, fire in `create_commit`, import)
- Modify: `src/lib.rs:14` (re-export `CommitEvent`)
- Modify: `model/ids.toml`, `model/ledger.toml`, `features/suites/graph.feature`

**Interfaces:**
- Consumes: `CommitData`, `CommitOperation` (existing, `temporal.rs`), `ContentHash` (existing), `TemporalGraphDb::create_entity`/`update_entity`/`head_commit` (existing).
- Produces:
  - `pub struct CommitEvent { pub commit_hash: ContentHash, pub commit: CommitData }` (derives `Debug, Clone, Serialize, Deserialize`).
  - `TemporalGraphDb::subscribe_commits(&mut self) -> std::sync::mpsc::Receiver<CommitEvent>`.

- [ ] **Step 1: Write the failing test**

Add this test inside the existing `distribution_seam_tests` module in `src/graph/db.rs` (below the HS-16 test):

```rust
    #[test]
    fn commit_log_publishes_events_to_subscribers_hs_17() {
        let mut graph = TemporalGraphDb::new();
        let rx = graph.subscribe_commits();

        // A create publishes exactly one event carrying a CreateEntity op.
        let id = graph
            .create_entity(EntityType::new("Doc"), HashMap::new(), "bdd", "create")
            .unwrap();
        let event = rx.try_recv().expect("create publishes a commit event");
        assert_eq!(event.commit_hash, *graph.head_commit().unwrap());
        assert!(matches!(
            event.commit.operations.as_slice(),
            [CommitOperation::CreateEntity { .. }]
        ));

        // An idempotent re-create performs no commit, so nothing is published.
        let _ = graph
            .create_entity(EntityType::new("Doc"), HashMap::new(), "bdd", "create")
            .unwrap();
        assert!(rx.try_recv().is_err(), "idempotent create must not publish");

        // A distinct mutation publishes the next event.
        graph
            .update_entity(
                &id,
                HashMap::from([("v".into(), PropertyValue::Integer(1))]),
                "bdd",
                "update",
            )
            .unwrap();
        let event = rx.try_recv().expect("update publishes a commit event");
        assert!(matches!(
            event.commit.operations.as_slice(),
            [CommitOperation::UpdateEntity { .. }]
        ));
    }
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --lib commit_log_publishes_events_to_subscribers_hs_17`
Expected: FAIL — compile error: no method `subscribe_commits` on `TemporalGraphDb` and `CommitEvent` unresolved.

- [ ] **Step 3: Implement the CommitEvent type**

In `src/graph/temporal.rs`, add the `ContentHash` import. Change the import block (lines 1-3) from:
```rust
use std::fmt;

use serde::{Deserialize, Serialize};
```
to:
```rust
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::storage::content::ContentHash;
```

Then, immediately after the `CommitData` struct (after line 65 `}`), add:
```rust

/// A commit paired with its content hash, published to commit-log subscribers.
/// Carries the full `CommitData` (including per-operation records) so observers
/// can filter events — e.g. only relationship operations — without a CAS read.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitEvent {
    pub commit_hash: ContentHash,
    pub commit: CommitData,
}
```

- [ ] **Step 4: Wire the subscription into TemporalGraphDb**

In `src/graph/db.rs`, extend the `temporal` import at line 9 from:
```rust
use super::temporal::{Clock, CommitData, CommitOperation, SystemClock, Timestamp};
```
to:
```rust
use super::temporal::{Clock, CommitData, CommitEvent, CommitOperation, SystemClock, Timestamp};
```

Add the subscriber field to the struct. Change lines 34-36 from:
```rust
    clock: Box<dyn Clock>,
    next_relationship_nonce: u64,
}
```
to:
```rust
    clock: Box<dyn Clock>,
    next_relationship_nonce: u64,
    commit_subscribers: Vec<std::sync::mpsc::Sender<CommitEvent>>,
}
```

Initialize it in `with_clock`. Change lines 59-60 from:
```rust
            clock,
            next_relationship_nonce: 0,
```
to:
```rust
            clock,
            next_relationship_nonce: 0,
            commit_subscribers: Vec::new(),
```

Add the `subscribe_commits` method. Immediately after the `head_commit` accessor (after line 755 `}`), add:
```rust

    /// Subscribe to the commit log. Returns a receiver yielding a `CommitEvent`
    /// for every commit created after this call, in commit order. External
    /// observers (e.g. a replication or relationship-index service) use this to
    /// follow mutations without polling. Receivers whose consumer has been
    /// dropped are pruned on the next commit.
    pub fn subscribe_commits(&mut self) -> std::sync::mpsc::Receiver<CommitEvent> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.commit_subscribers.push(tx);
        rx
    }
```

Fire the event in `create_commit`. Change lines 781-783 from:
```rust
        self.commit_log.push(hash.clone());
        self.head_commit = Some(hash.clone());
        Ok(hash)
```
to:
```rust
        self.commit_log.push(hash.clone());
        self.head_commit = Some(hash.clone());

        if !self.commit_subscribers.is_empty() {
            let event = CommitEvent {
                commit_hash: hash.clone(),
                commit: commit.clone(),
            };
            self.commit_subscribers
                .retain(|tx| tx.send(event.clone()).is_ok());
        }

        Ok(hash)
```

- [ ] **Step 5: Re-export CommitEvent**

In `src/lib.rs`, change line 14 from:
```rust
pub use graph::temporal::{Clock, CommitData, CommitOperation, SystemClock, TestClock, Timestamp};
```
to:
```rust
pub use graph::temporal::{
    Clock, CommitData, CommitEvent, CommitOperation, SystemClock, TestClock, Timestamp,
};
```

- [ ] **Step 6: Run the test to verify it passes**

Run: `cargo test --lib commit_log_publishes_events_to_subscribers_hs_17`
Expected: PASS.

- [ ] **Step 7: Register the HS-17 capability**

Append to `model/ids.toml`:
```toml

[[id]]
id = "HS-17"
level = "build"
suite = "graph"
statement = "The temporal graph publishes a commit event to subscribers on each mutation."
```

Append to `model/ledger.toml`:
```toml

[[claim]]
id = "HS-17"
level = "build"
feature = "graph"
statement = "The temporal graph publishes a commit event to subscribers on each mutation."
```

Append to `features/suites/graph.feature`:
```gherkin

  @HS-17 @build
  Scenario: The temporal graph publishes a commit event to subscribers on each mutation
    Given a subscriber is attached to the temporal graph commit log
    When an entity is created and then updated
    Then the subscriber receives one commit event per mutation
```

Regenerate the conformance doc:
Run: `just model-write`
Expected: `CONFORMANCE.md` rewritten to list HS-17; exits 0.

- [ ] **Step 8: Run the full gate**

Run: `just vv`
Expected: PASS — "vv: the acceptance gate passed".

- [ ] **Step 9: Commit**

```bash
git add src/graph/temporal.rs src/graph/db.rs src/lib.rs \
        model/ids.toml model/ledger.toml features/suites/graph.feature CONFORMANCE.md
git commit -m "feat(graph): commit-log subscription hook + CommitEvent (HS-17)"
```

---

## Task 3: Close out the storage-seams epic (HS1 note)

**Files:** none (informational — HS1 is deferred to its own plan).

- [ ] **Step 1: Confirm scope boundary**

HS1 (backend-generic `ContentAddressingSystem`) is intentionally **not** in this plan. It threads a `B: Backend` type parameter through `TemporalGraphDb`, `OntologicalGraphDb`, `Ontology::store/load`, `PipelineCertificate::store/load`, and the `class_cas` accessor across five files, and it is Slice 3 in the design sequencing (the tracer bullet does not need it). It gets a dedicated plan. This task exists only to record that HS2 + HS3 close the low-risk portion of the epic; leave `hologram-storage#2` (HS1) open.

---

## Self-Review

**1. Spec coverage.** This plan implements two of the three children of Epic A (`hologram-storage#5`): HS2 (`hologram-storage#3`) via Task 1 and HS3 (`hologram-storage#4`) via Task 2. HS1 (`hologram-storage#2`) is explicitly deferred (Task 3) per the design's Slice-3 sequencing — a documented gap, not an omission.

**2. Placeholder scan.** No banned tokens are present; every step shows the exact old→new code, exact TOML/Gherkin to append, and exact commands with expected output. No step defers detail.

**3. Type consistency.** `CommitEvent { commit_hash: ContentHash, commit: CommitData }` is defined once (Task 2 Step 3) and consumed with those exact field names in the test (Step 1) and the `create_commit` fan-out (Step 4). `subscribe_commits(&mut self) -> Receiver<CommitEvent>` matches its call site in the test. The serde derives added in Task 1 match the types round-tripped in that task's test. The `create_relationship` argument list (7 args) matches the current signature; `get_entity`/`get_relationship` are used as returning `Option<&Entity>`/`Option<&Relationship>`.

**4. Ambiguity check.** Suite is `graph` for both IDs; both scenarios are tagged `@build` to match the `level` in `ids.toml`/`ledger.toml`. The idempotent-create behavior (no event) is asserted explicitly so the fan-out placement (after HEAD advance, inside the commit-only path) is pinned.
