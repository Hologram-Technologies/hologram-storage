//! Cross-check the model, Gherkin scenarios, and executable test names.

use std::collections::BTreeSet;
use std::path::Path;

use repo_model::Model;

use crate::runner::{SuiteReport, scenarios_in};

/// The result of a conformance consistency check.
#[derive(Clone, Debug, Default)]
pub struct HonestyReport {
    /// Human-readable violations.
    pub violations: Vec<String>,
    /// Registered IDs checked.
    pub ids_checked: usize,
    /// Scenarios checked.
    pub scenarios_checked: usize,
}

impl HonestyReport {
    /// Whether no violations were found.
    pub fn is_clean(&self) -> bool {
        self.violations.is_empty()
    }
}

/// Check that every registered capability has a scenario and a test.
pub fn check_honesty(root: &Path, tests: &BTreeSet<String>) -> std::io::Result<HonestyReport> {
    let mut report = HonestyReport::default();
    let model = match Model::load(&root.join("model")) {
        Ok(model) => model,
        Err(error) => {
            report
                .violations
                .push(format!("model failed to load: {error}"));
            return Ok(report);
        }
    };
    if let Err(error) = model.check() {
        report
            .violations
            .push(format!("model failed validation: {error}"));
    }

    let suites: SuiteReport = scenarios_in(&root.join("features/suites"))?;
    report.ids_checked = model.ids.id.len();
    report.scenarios_checked = suites.scenarios.len();
    let scenario_ids = suites.ids();

    for row in &model.ids.id {
        if !scenario_ids.contains(row.id.as_str()) {
            report
                .violations
                .push(format!("R3: {} is registered but has no scenario", row.id));
        }
        let slug = row.id.to_lowercase().replace('-', "_");
        if !tests.iter().any(|name| name.ends_with(&slug)) {
            report.violations.push(format!(
                "R3: {} is registered but no test name ends with `{slug}`",
                row.id
            ));
        }
    }

    for scenario in &suites.scenarios {
        let Some(row) = model.ids.get(&scenario.id) else {
            report.violations.push(format!(
                "scenario `{}` names unregistered ID `{}`",
                scenario.statement, scenario.id
            ));
            continue;
        };
        if scenario.level != row.level.as_str() {
            report.violations.push(format!(
                "{} is tagged `{}` but registered as `{}`",
                scenario.id,
                scenario.level,
                row.level.as_str()
            ));
        }
        if scenario.suite != row.suite {
            report.violations.push(format!(
                "{} is in suite `{}` but registered in `{}`",
                scenario.id, scenario.suite, row.suite
            ));
        }
        if scenario.steps.is_empty() {
            report
                .violations
                .push(format!("{} has no executable-looking steps", scenario.id));
        }
        for step in &scenario.steps {
            let lower = step.to_lowercase();
            if lower.contains("pending")
                || lower.contains("skip")
                || lower.contains(concat!("to", "do"))
            {
                report
                    .violations
                    .push(format!("{} contains a deferred step: {step}", scenario.id));
            }
        }
    }

    // A test name with the repository's ID prefix is itself a claim and must
    // have a row in the model.
    let prefixes: BTreeSet<String> = model
        .ids
        .id
        .iter()
        .filter_map(|row| row.id.split('-').next().map(str::to_lowercase))
        .collect();
    for name in tests {
        let tail = name.rsplit("::").next().unwrap_or(name);
        let mut parts = tail.rsplitn(3, '_');
        let digits = parts.next().unwrap_or_default();
        let letters = parts.next().unwrap_or_default();
        if digits.len() == 2
            && digits.bytes().all(|byte| byte.is_ascii_digit())
            && letters.len() == 2
            && prefixes.contains(letters)
        {
            let id = format!("{}-{digits}", letters.to_uppercase());
            if model.ids.get(&id).is_none() {
                report
                    .violations
                    .push(format!("test `{name}` names unregistered ID `{id}`"));
            }
        }
    }

    Ok(report)
}
