# `just vv` is the normative acceptance gate. Each other recipe is a focused slice.

default: vv

vv: fmt-check model lint test features bdd
    @echo "vv: the acceptance gate passed"

model:
    cargo xtask validate

model-write:
    cargo xtask check-model --write

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all -- --check

lint:
    cargo clippy --workspace --all-targets -- -D warnings

test:
    cargo test --workspace

features:
    cargo check --workspace --all-features --all-targets

bdd:
    cargo test -p repo-conformance

deny:
    cargo deny --all-features check
