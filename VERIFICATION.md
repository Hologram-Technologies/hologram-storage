# VERIFICATION

The repository checks are deliberately split by responsibility:

| Recipe | Responsibility |
| --- | --- |
| `just fmt-check` | formatting is stable and reviewable |
| `just model` | the TOML model and generated `CONFORMANCE.md` agree |
| `just lint` | clippy finds no warnings under the workspace policy |
| `just test` | the full Rust test suite passes |
| `just features` | optional features compile with all targets |
| `just bdd` | every registered ID has a Gherkin scenario and executable test |
| `just deny` | dependency advisories, licenses, sources, and wildcards are checked |
| `just vv` | the complete acceptance gate |

Run `just model-write` after changing `model/*.toml` to regenerate the committed
conformance index.

The BDD gate is falsifiable: removing a scenario, changing its level, or
renaming its corresponding test causes `just bdd` to fail.
