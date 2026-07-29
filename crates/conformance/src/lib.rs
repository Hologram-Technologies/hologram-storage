//! The repository's lightweight Gherkin reader and conformance meta-gate.

pub mod meta;
pub mod runner;

pub use meta::{HonestyReport, check_honesty};
pub use runner::{Scenario, SuiteReport, scenarios_in};
