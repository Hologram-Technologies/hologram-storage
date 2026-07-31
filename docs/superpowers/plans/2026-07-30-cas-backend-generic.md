# HS1 Increment 1: Backend-Generic ContentAddressingSystem — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make `ContentAddressingSystem` generic over the synchronous `Backend` trait (defaulting to `InMemoryBackend`), delegating fully to the backend with no shadow map, so a durable or otherwise custom byte backend can be injected — the first increment of HS1.

**Architecture:** A defaulted type parameter (`B = InMemoryBackend`) means every existing use of `ContentAddressingSystem` — the field in `TemporalGraphDb`, the per-class stores in `OntologicalGraphDb`, and the `&mut ContentAddressingSystem` parameters on `Ontology`/`PipelineCertificate` — keeps compiling unchanged. The only ripple is that `hash_content` (a pure blake3 helper) can no longer be an associated function on a generic type without a turbofish, so it is lifted to a free function. Graph/ontology type-parameter propagation is a separate increment.

**Tech Stack:** Rust (edition 2024, MSRV 1.89), blake3, the existing `Backend`/`InMemoryBackend` in `src/storage/backend.rs`, and the model-first BDD gate (`just vv`).

## Global Constraints

- **Rust edition 2024, MSRV 1.89.** No new dependencies.
- **Full delegation:** `ContentAddressingSystem<B>` holds `backend: B` and no `HashMap` — bytes live only in the backend.
- **No cluster concepts** enter this crate; this is a local storage seam only.
- **Sync only:** generic over `Backend` (sync), not `AsyncBackend`. Replicated (async) backing is out of scope; graph-data replication is CDC-driven (design §5.4, revised in Task 2).
- **Conformance:** register `HS-18` in lockstep — `[[id]]` in `model/ids.toml`, matching `[[claim]]` in `model/ledger.toml` (same id/level, `feature = <suite>`), a `@HS-18 @build` scenario in `features/suites/storage.feature`, and a `#[test]` ending in `hs_18`. Run `just model-write` after the TOML edits.
- **Gate:** `just vv` passes before each commit. No banned tokens (`TODO`, `FIXME`, `unimplemented!`, "for now").

---

## File Structure

- **Modify** `src/storage/content.rs` — generic `ContentAddressingSystem<B>`, free `hash_content`, updated inherent methods + tests.
- **Modify** `src/graph/entity.rs:102`, `src/graph/relationship.rs:105` — call the free `hash_content`.
- **Modify** `src/lib.rs` / `src/storage/mod.rs` — re-export the free `hash_content`.
- **Modify** `model/ids.toml`, `model/ledger.toml`, `features/suites/storage.feature`; regenerate `CONFORMANCE.md`.
- **Modify** `docs/superpowers/specs/2026-07-29-distributed-triplication-design.md` — revise §5.4 (Task 2).

---

## Task 0: Branch

- [ ] **Step 1: Branch off main**

```bash
cd /Users/auser/work/uor/hologram/hologram-storage
git checkout main && git pull --ff-only
git checkout -b feat/cas-backend-generic
```
Expected: `Switched to a new branch 'feat/cas-backend-generic'`.

---

## Task 1: Generic `ContentAddressingSystem<B>` + free `hash_content`

**Files:**
- Modify: `src/storage/content.rs`, `src/graph/entity.rs`, `src/graph/relationship.rs`, `src/storage/mod.rs`, `src/lib.rs`
- Modify: `model/ids.toml`, `model/ledger.toml`, `features/suites/storage.feature`

**Interfaces:**
- Consumes: `Backend`, `InMemoryBackend` (`src/storage/backend.rs`), `StorageError`.
- Produces: `pub struct ContentAddressingSystem<B: Backend = InMemoryBackend>`; `ContentAddressingSystem::<InMemoryBackend>::new()`; `ContentAddressingSystem::<B>::with_backend(B)`; `store`/`retrieve`/`contains`/`delete` (unchanged signatures); free `pub fn hash_content(&[u8]) -> ContentHash`.

- [ ] **Step 1: Write the failing test**

Add a test that injects a non-default backend, inside the `#[cfg(test)] mod tests` in `src/storage/content.rs` (append before the module's closing brace):

```rust
    #[test]
    fn generic_over_an_injected_backend_hs_18() {
        use crate::storage::backend::InMemoryBackend;
        // Construct over an explicit backend (not the default constructor).
        let mut cas = ContentAddressingSystem::with_backend(InMemoryBackend::new());
        let hash = cas.store(b"pluggable backend".to_vec()).unwrap();
        assert_eq!(cas.retrieve(&hash).unwrap(), Some(b"pluggable backend".to_vec()));
        assert!(cas.contains(&hash).unwrap());
        // The free hash_content agrees with what store produced.
        assert_eq!(hash, hash_content(b"pluggable backend"));
        assert!(cas.delete(&hash).unwrap());
        assert!(!cas.contains(&hash).unwrap());
    }
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --lib content::tests::generic_over_an_injected_backend_hs_18`
Expected: FAIL — compile error: no function `with_backend`, and `hash_content` is not in scope as a free function.

- [ ] **Step 3: Rewrite `content.rs` to be backend-generic**

Replace the current struct, `Default`, and `impl` block (the whole region from `#[derive(Debug)] pub struct ContentAddressingSystem` through the end of its `impl`, i.e. `content.rs:41`–`85`) with:

```rust
/// Compute the blake3 content hash of `content`. Pure; independent of any store.
pub fn hash_content(content: &[u8]) -> ContentHash {
    ContentHash(*blake3::hash(content).as_bytes())
}

/// Content-addressing system over a pluggable byte [`Backend`].
///
/// Stores content keyed by its blake3 hash. Storing the same content twice is
/// idempotent and returns the same hash. Defaults to an in-memory backend; pass
/// any [`Backend`] via [`ContentAddressingSystem::with_backend`] to make the
/// snapshot bytes durable or otherwise custom-stored.
#[derive(Debug)]
pub struct ContentAddressingSystem<B: Backend = InMemoryBackend> {
    backend: B,
}

impl Default for ContentAddressingSystem<InMemoryBackend> {
    fn default() -> Self {
        Self::new()
    }
}

impl ContentAddressingSystem<InMemoryBackend> {
    /// Create an in-memory content-addressing system.
    pub fn new() -> Self {
        Self {
            backend: InMemoryBackend::new(),
        }
    }
}

impl<B: Backend> ContentAddressingSystem<B>
where
    B::Error: Into<StorageError>,
{
    /// Create a content-addressing system over an explicit backend.
    pub fn with_backend(backend: B) -> Self {
        Self { backend }
    }

    /// Compute the blake3 hash of the given content.
    pub fn hash_content(content: &[u8]) -> ContentHash {
        hash_content(content)
    }

    /// Store content and return its hash. Idempotent for identical content.
    pub fn store(&mut self, content: Vec<u8>) -> Result<ContentHash, StorageError> {
        let hash = hash_content(&content);
        self.backend
            .put(hash.as_bytes(), &content)
            .map_err(Into::into)?;
        Ok(hash)
    }

    /// Retrieve content by hash.
    pub fn retrieve(&self, hash: &ContentHash) -> Result<Option<Vec<u8>>, StorageError> {
        self.backend.get(hash.as_bytes()).map_err(Into::into)
    }

    /// Check if content exists for the given hash.
    pub fn contains(&self, hash: &ContentHash) -> Result<bool, StorageError> {
        self.backend.exists(hash.as_bytes()).map_err(Into::into)
    }

    /// Delete content by hash. Returns `true` if it existed.
    pub fn delete(&mut self, hash: &ContentHash) -> Result<bool, StorageError> {
        self.backend.delete(hash.as_bytes()).map_err(Into::into)
    }
}
```

(The inherent `hash_content` stays so internal/existing associated-style calls keep a home; external callers move to the free function in Step 4. Add `use crate::storage::backend::{Backend, InMemoryBackend};` to the imports at the top of `content.rs` if not already present.)

- [ ] **Step 4: Point the external `hash_content` callers at the free function**

The two callers outside `content.rs` use the associated form, which no longer infers `B`. In `src/graph/entity.rs`, change line 102:
```rust
    let hash = ContentAddressingSystem::hash_content(&bytes);
```
to use the free function via the import already present (`use crate::storage::content::ContentAddressingSystem;` at `entity.rs:94`) — replace that `use` line with the free function and update the call:
```rust
    use crate::storage::content::hash_content;
```
```rust
    let hash = hash_content(&bytes);
```

In `src/graph/relationship.rs`, the module already imports `ContentHash` from `crate::storage::content`; change line 105:
```rust
    let hash = ContentAddressingSystem::hash_content(&bytes);
```
to:
```rust
    let hash = crate::storage::content::hash_content(&bytes);
```

- [ ] **Step 5: Re-export the free `hash_content`**

In `src/storage/mod.rs`, add `hash_content` to the `content` re-export so it is reachable as `crate::storage::hash_content` and (via `lib.rs`) `hologram_storage::hash_content`. Then in `src/lib.rs`, add `hash_content` to the `pub use storage::{...}` list (alongside `ContentAddressingSystem, ContentHash`).

- [ ] **Step 6: Run the injected-backend test**

Run: `cargo test --lib content::tests::generic_over_an_injected_backend_hs_18`
Expected: PASS.

- [ ] **Step 7: Run the whole crate's tests (regression)**

Run: `cargo test --lib`
Expected: PASS — all existing content/graph/ontology tests still green (they use the default backend via the defaulted type parameter). If a `content.rs` test still calls `ContentAddressingSystem::hash_content(...)`, it resolves through the retained inherent method; no change needed there.

- [ ] **Step 8: Register HS-18**

Append to `model/ids.toml`:
```toml

[[id]]
id = "HS-18"
level = "build"
suite = "storage"
statement = "The content-addressing system is generic over a pluggable byte backend."
```

Append to `model/ledger.toml`:
```toml

[[claim]]
id = "HS-18"
level = "build"
feature = "storage"
statement = "The content-addressing system is generic over a pluggable byte backend."
```

Append to `features/suites/storage.feature`:
```gherkin

  @HS-18 @build
  Scenario: The content-addressing system is generic over a pluggable byte backend
    Given a content-addressing system built over an explicit backend
    When content is stored and retrieved through it
    Then the bytes round-trip and the store reports the content present
```

Regenerate: `just model-write` (rewrites `CONFORMANCE.md`).

- [ ] **Step 9: Run the full gate**

Run: `just vv`
Expected: PASS — "vv: the acceptance gate passed".

- [ ] **Step 10: Commit**

```bash
git add src/storage/content.rs src/graph/entity.rs src/graph/relationship.rs \
        src/storage/mod.rs src/lib.rs model/ids.toml model/ledger.toml \
        features/suites/storage.feature CONFORMANCE.md
git commit -m "feat(storage): backend-generic ContentAddressingSystem (HS-18)"
```

---

## Task 2: Revise design spec §5.4

Record the approved decision that the async `ReplicatedStore` does not back the sync CAS; graph-data replication is CDC-driven via the HS3 commit-log hook.

**Files:** Modify `docs/superpowers/specs/2026-07-29-distributed-triplication-design.md`.

- [ ] **Step 1: Update §5.4 and the HS1 sequencing note**

In §5.4 ("The bridge: `ReplicatedStore : AsyncBackend`"), add a note that the CAS/graph are synchronous, so `ReplicatedStore` (async) is used for **blob-level** RF=3 quorum (network side), while **graph snapshots** are made durable through a synchronous injected `Backend` (HS1) and replicated **eventually via the HS3 commit-log CDC hook** — not by backing the sync CAS with an async store. Keep the existing text but mark the transparent-async-injection idea as superseded for the graph path.

- [ ] **Step 2: Commit**

```bash
git add docs/superpowers/specs/2026-07-29-distributed-triplication-design.md
git commit -m "docs: revise spec §5.4 — sync CAS + CDC-driven graph replication"
```

---

## Self-Review

**1. Spec coverage.** Delivers the first, self-contained increment of HS1 (`hologram-storage#2`): a backend-generic `ContentAddressingSystem` with full delegation. The `TemporalGraphDb<B>`/`OntologicalGraphDb<B>` propagation is explicitly a later increment (noted in the goal/architecture), so this is a scoped subset, not a gap. Task 2 keeps the design doc honest about the revised §5.4 decision.

**2. Placeholder scan.** No banned tokens. Every step is exact old→new code, exact TOML/Gherkin, and exact commands with expected output.

**3. Type consistency.** `with_backend(B)`, `store`/`retrieve`/`contains`/`delete`, and the free `hash_content` are defined in Task 1 Step 3 and used with those exact names in the test (Step 1) and the external call-site edits (Step 4). The defaulted parameter `B = InMemoryBackend` keeps `TemporalGraphDb`/`OntologicalGraphDb`/`Ontology`/`PipelineCertificate` compiling without edits — verified by the full `cargo test --lib` regression in Step 7.

**4. Ambiguity check.** The retained inherent `hash_content` means in-file (`content.rs`) associated-style calls need no change, while the two external callers move to the free function; both paths are spelled out. `store`'s `put(hash.as_bytes(), &content)` relies on `&[u8; 32]` coercing to `&[u8]`, which it does.
