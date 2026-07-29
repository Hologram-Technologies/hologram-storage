//! Typed registries parsed from `model/*.toml`.
//!
//! The model is the single source for conformance IDs. The generated
//! `CONFORMANCE.md` file is checked by `xtask` so documentation cannot drift
//! away from the register.

pub mod codegen;
pub mod registry;

pub use registry::{Claim, IdRow, Level};

use std::path::{Path, PathBuf};

/// The complete repository model.
#[derive(Debug, Clone)]
pub struct Model {
    /// The claim ledger.
    pub ledger: registry::Ledger,
    /// The conformance ID register.
    pub ids: registry::Ids,
    /// External authorities cited by the repository.
    pub authorities: registry::Authorities,
}

/// A model loading or consistency failure.
#[derive(Debug)]
pub enum ModelError {
    /// A model file could not be read.
    Io(PathBuf, std::io::Error),
    /// A model file could not be parsed.
    Parse(PathBuf, toml::de::Error),
    /// Model files disagree or contain invalid rows.
    Inconsistent(String),
}

impl std::fmt::Display for ModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(path, error) => write!(f, "reading {}: {error}", path.display()),
            Self::Parse(path, error) => write!(f, "parsing {}: {error}", path.display()),
            Self::Inconsistent(message) => write!(f, "model is inconsistent: {message}"),
        }
    }
}

impl std::error::Error for ModelError {}

impl Model {
    /// Load all model files from `dir`.
    pub fn load(dir: &Path) -> Result<Self, ModelError> {
        Ok(Self {
            ledger: read(dir, "ledger.toml")?,
            ids: read(dir, "ids.toml")?,
            authorities: read(dir, "authorities.toml")?,
        })
    }

    /// Load and validate the model from the repository root.
    pub fn load_from_repo_root() -> Result<Self, ModelError> {
        Self::load(&repo_root().join("model"))
    }

    /// Validate the model's internal references and uniqueness constraints.
    pub fn check(&self) -> Result<(), ModelError> {
        self.ledger.check()?;
        let mut ids = std::collections::BTreeSet::new();
        for row in &self.ids.id {
            if !ids.insert(&row.id) {
                return Err(ModelError::Inconsistent(format!(
                    "{}: registered more than once",
                    row.id
                )));
            }
            if row.statement.trim().is_empty() || row.suite.trim().is_empty() {
                return Err(ModelError::Inconsistent(format!(
                    "{}: every ID needs a statement and suite",
                    row.id
                )));
            }
        }

        let mut claims = std::collections::BTreeSet::new();
        for claim in &self.ledger.claim {
            if !claims.insert(&claim.id) {
                return Err(ModelError::Inconsistent(format!(
                    "{}: claim appears more than once",
                    claim.id
                )));
            }
            if !ids.contains(&claim.id) {
                return Err(ModelError::Inconsistent(format!(
                    "{}: claim is not in model/ids.toml",
                    claim.id
                )));
            }
            if claim.statement.trim().is_empty() {
                return Err(ModelError::Inconsistent(format!(
                    "{}: claim has no statement",
                    claim.id
                )));
            }
            let row = self.ids.get(&claim.id).expect("claim ID was checked above");
            if row.level != claim.level {
                return Err(ModelError::Inconsistent(format!(
                    "{}: level differs between ids.toml and ledger.toml",
                    claim.id
                )));
            }
            if claim.feature.as_deref() != Some(row.suite.as_str()) {
                return Err(ModelError::Inconsistent(format!(
                    "{}: ledger feature does not match its registered suite",
                    claim.id
                )));
            }
        }

        for row in &self.ids.id {
            if !claims.contains(&row.id) {
                return Err(ModelError::Inconsistent(format!(
                    "{}: registered ID has no ledger claim",
                    row.id
                )));
            }
        }

        for authority in &self.authorities.authority {
            if authority.citation.trim().is_empty() {
                return Err(ModelError::Inconsistent(format!(
                    "{}: authority has no citation",
                    authority.id
                )));
            }
            for id in &authority.realized_by {
                if !ids.contains(id) {
                    return Err(ModelError::Inconsistent(format!(
                        "{}: authority references unknown ID {id}",
                        authority.id
                    )));
                }
            }
        }

        Ok(())
    }
}

fn read<T: serde::de::DeserializeOwned>(dir: &Path, name: &str) -> Result<T, ModelError> {
    let path = dir.join(name);
    let text =
        std::fs::read_to_string(&path).map_err(|error| ModelError::Io(path.clone(), error))?;
    toml::from_str(&text).map_err(|error| ModelError::Parse(path, error))
}

/// Resolve the workspace root from this crate's manifest directory.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("repo-model is expected under crates/model")
        .to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_is_consistent() {
        Model::load_from_repo_root()
            .expect("model loads")
            .check()
            .expect("model checks");
    }
}
