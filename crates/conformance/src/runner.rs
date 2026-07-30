//! Read the Gherkin suites used by the BDD gate.

use std::collections::BTreeSet;
use std::path::Path;

/// A parsed Gherkin scenario.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Scenario {
    /// Conformance ID from the first tag.
    pub id: String,
    /// Evidence level from the second tag.
    pub level: String,
    /// Scenario title.
    pub statement: String,
    /// Filename stem of the suite.
    pub suite: String,
    /// Gherkin steps.
    pub steps: Vec<String>,
}

/// All suites found in a directory.
#[derive(Clone, Debug, Default)]
pub struct SuiteReport {
    /// Parsed scenarios.
    pub scenarios: Vec<Scenario>,
    /// Number of `.feature` files read.
    pub files: usize,
}

/// Parse every `.feature` file in `dir`.
pub fn scenarios_in(dir: &Path) -> std::io::Result<SuiteReport> {
    let mut report = SuiteReport::default();
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|entry| entry.path());

    for entry in entries {
        let path = entry.path();
        if path
            .extension()
            .is_none_or(|extension| extension != "feature")
        {
            continue;
        }
        report.files += 1;
        let suite = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let text = std::fs::read_to_string(path)?;
        let mut tags = Vec::new();
        let mut current = None;

        for raw in text.lines() {
            let line = raw.trim();
            if line.starts_with('@') {
                tags = line
                    .split_whitespace()
                    .map(|tag| tag.trim_start_matches('@').to_owned())
                    .collect();
                continue;
            }
            if let Some(title) = line.strip_prefix("Scenario:") {
                if let Some(scenario) = current.take() {
                    report.scenarios.push(scenario);
                }
                current = Some(Scenario {
                    id: tags.first().cloned().unwrap_or_default(),
                    level: tags.get(1).cloned().unwrap_or_default(),
                    statement: title.trim().to_owned(),
                    suite: suite.clone(),
                    steps: Vec::new(),
                });
                tags.clear();
                continue;
            }
            if let Some(scenario) = current.as_mut() {
                for keyword in ["Given ", "When ", "Then ", "And ", "But "] {
                    if line.starts_with(keyword) {
                        scenario.steps.push(line.to_owned());
                        break;
                    }
                }
            }
        }
        if let Some(scenario) = current {
            report.scenarios.push(scenario);
        }
    }

    Ok(report)
}

impl SuiteReport {
    /// Return all IDs named by scenarios.
    pub fn ids(&self) -> BTreeSet<&str> {
        self.scenarios
            .iter()
            .map(|scenario| scenario.id.as_str())
            .collect()
    }
}
