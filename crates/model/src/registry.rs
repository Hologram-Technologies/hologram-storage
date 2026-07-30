//! The typed shape of the repository's TOML registries.

use serde::Deserialize;

use crate::ModelError;

/// The evidence level assigned to a claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    /// Built and exercised in this repository.
    Build,
    /// Measured and reported without being asserted as established.
    Open,
    /// Reproduced from an external authority.
    SomeTrue,
}

impl Level {
    /// Return the TOML and documentation spelling of this level.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Build => "build",
            Self::Open => "open",
            Self::SomeTrue => "some-true",
        }
    }
}

/// `model/ids.toml`.
#[derive(Debug, Clone, Deserialize)]
pub struct Ids {
    /// Schema identifier.
    pub spec: String,
    /// Registered conformance IDs.
    pub id: Vec<IdRow>,
}

impl Ids {
    /// Find a registered ID.
    pub fn get(&self, id: &str) -> Option<&IdRow> {
        self.id.iter().find(|row| row.id == id)
    }
}

/// One registered conformance ID.
#[derive(Debug, Clone, Deserialize)]
pub struct IdRow {
    /// Stable ID, such as `HS-01`.
    pub id: String,
    /// Evidence level.
    pub level: Level,
    /// Gherkin suite filename stem.
    pub suite: String,
    /// Human-readable capability statement.
    pub statement: String,
}

/// `model/ledger.toml`.
#[derive(Debug, Clone, Deserialize)]
pub struct Ledger {
    /// Schema identifier.
    pub spec: String,
    /// Claims corresponding to the ID register.
    pub claim: Vec<Claim>,
}

/// One claim in the ledger.
#[derive(Debug, Clone, Deserialize)]
pub struct Claim {
    /// The corresponding conformance ID.
    pub id: String,
    /// Evidence level.
    pub level: Level,
    /// Claim text.
    pub statement: String,
    /// Gherkin suite filename stem.
    #[serde(default)]
    pub feature: Option<String>,
}

/// `model/authorities.toml`.
#[derive(Debug, Clone, Deserialize)]
pub struct Authorities {
    /// Schema identifier.
    pub spec: String,
    /// External authorities cited by the repository.
    pub authority: Vec<AuthorityRow>,
}

/// One external authority.
#[derive(Debug, Clone, Deserialize)]
pub struct AuthorityRow {
    /// Stable authority ID.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Citation or URL.
    pub citation: String,
    /// Checksum, or `none` when no artifact is committed.
    pub checksum: String,
    /// IDs that provide evidence for this authority.
    #[serde(default)]
    pub realized_by: Vec<String>,
}

impl Ledger {
    /// Keep the public error type available to downstream gate extensions.
    pub fn check(&self) -> Result<(), ModelError> {
        if self.spec.trim().is_empty() {
            return Err(ModelError::Inconsistent("ledger has no spec".into()));
        }
        Ok(())
    }
}
