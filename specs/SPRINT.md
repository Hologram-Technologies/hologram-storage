# Sprint: Prism Resolution Layer

**Branch**: `feat/prism-resolution-layer`
**Plan**: [specs/plan/prism-resolution-layer.md](plan/prism-resolution-layer.md)

## Context

Implements the Prism algebraic resolution layer (derived from the Prism JSON-LD ontology) and prepares `hologram-storage` for integration into `hologram-network` for distributed query scaling.

## Progress

| Phase | Description | Status |
|-------|-------------|--------|
| Setup | Branch, SPRINT.md, plan doc | Done |
| 1 | `src/ontology/fiber.rs` — FiberId, BindingValue, BindingSet, FiberBudget | Done |
| 2 | `src/ontology/pipeline.rs` — QueryConstraint, ConstrainedQuery, PipelineSession, PipelineStage, PipelineResult | Done |
| 3 | `src/ontology/certificate.rs` — PipelineCertificate, AttestationId | Done |
| 4 | `src/ontology/registry.rs` — Resolver trait, ResolverRegistry | Done |
| 5 | `src/ontology/session.rs` — SessionComposer, ComposedResult | Done |
| 6 | Wire into `src/ontology/mod.rs` + `src/lib.rs` | Done |
| 7 | `src/graph/entity.rs` + `src/storage/content.rs` — add Serialize/Deserialize | Done |
| 8 | Update README.md with Prism layer docs | Done |
| 9 | Module restructure (codec/, graph/, storage/ subdirs) | Done |
| 10 | blake3 migration (`sha2` → `blake3`) | Pending |
| 11 | 7 serde adds on Prism/query types for wire transport | Pending |
| 12 | `AsyncBackend` trait + `SyncBackendAdapter` behind `async` feature | Pending |

## Planned: `hologram-network` Integration

See [specs/plan/prism-resolution-layer.md](plan/prism-resolution-layer.md) for full distributed architecture.

Key additions to `hologram-network` (separate sprint):
- `query/coordinator.rs` — `CoordinatedSession`
- `query/resolver/` — `RemoteEntityResolver`, `RelationshipIndexResolver`
- `storage/ris.rs` — Relationship Index Service
- `query/replication.rs` — commit log CDC replication

## Gate Results

- `cargo fmt -- --check`: Pending
- `cargo clippy -- -D warnings`: Pending
- `cargo test`: Pending (200+ tests expected)

## Previous Sprint

[Sprint: Ontology Semantic Layer](plan/ontology-semantic-layer.md) — 176 tests, all passing
