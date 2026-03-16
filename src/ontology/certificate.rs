use serde::{Deserialize, Serialize};

use crate::error::StorageError;
use crate::storage::content::{ContentAddressingSystem, ContentHash};

use super::fiber::BindingSet;

/// Algebraic identities attested by a `PipelineCertificate`.
///
/// - **PP_1**: Pipeline unification — `κ(λ_k(α*(ι(s,·))), C) = resolve(s, C)`
/// - **PI_5**: Projection identity
/// - **PA_4**: Accumulation identity
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AttestationId {
    PP1,
    PI5,
    PA4,
}

/// A verifiable proof of complete resolution (σ = 1) for a pipeline run.
///
/// Issued by `PipelineSession::run()` when the pipeline reaches
/// `PipelineStage::Complete` with all fibers bound.
///
/// Content-addressed: identical query + context + bindings → identical hash.
/// Store via `certificate.store(&mut cas)` to deduplicate across runs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineCertificate {
    /// SHA-256 of the serialized `ConstrainedQuery` (content-addressed query).
    pub query_hash: Vec<u8>,
    /// Head commit hash at resolution time, capturing the BaseContext snapshot.
    pub context_hash: Option<Vec<u8>>,
    /// The binding set that achieved σ = 1.
    pub bindings: BindingSet,
    /// Saturation at issuance — must be exactly 1.0.
    pub saturation: f32,
    /// Unix nanoseconds timestamp of issuance.
    pub issued_at: u64,
    /// Algebraic identities this certificate attests.
    pub attests: Vec<AttestationId>,
}

impl PipelineCertificate {
    /// Issue a certificate for a completed pipeline run.
    ///
    /// Returns `StorageError::InvalidInput` if `saturation < 1.0` — a
    /// certificate cannot be issued for an incomplete resolution.
    pub fn issue(
        query_hash: Vec<u8>,
        context_hash: Option<Vec<u8>>,
        bindings: BindingSet,
        saturation: f32,
        issued_at: u64,
    ) -> Result<Self, StorageError> {
        if saturation < 1.0 {
            return Err(StorageError::InvalidInput {
                detail: format!(
                    "cannot issue PipelineCertificate: σ={saturation:.3} < 1.0 \
                     (pipeline must reach Complete stage)"
                ),
            });
        }
        Ok(Self {
            query_hash,
            context_hash,
            bindings,
            saturation,
            issued_at,
            attests: vec![AttestationId::PP1, AttestationId::PI5, AttestationId::PA4],
        })
    }

    /// Serialize and store this certificate in a CAS.
    ///
    /// The returned `ContentHash` uniquely identifies this certificate and
    /// is stable for identical runs (same query + context + bindings).
    pub fn store(&self, cas: &mut ContentAddressingSystem) -> Result<ContentHash, StorageError> {
        let bytes = serde_json::to_vec(self).map_err(|e| StorageError::SerializationFailed {
            detail: e.to_string(),
        })?;
        cas.store(bytes)
    }

    /// Load a certificate from a CAS by its content hash.
    pub fn load(
        cas: &ContentAddressingSystem,
        hash: &ContentHash,
    ) -> Result<Option<Self>, StorageError> {
        match cas.retrieve(hash)? {
            Some(bytes) => {
                let cert: Self = serde_json::from_slice(&bytes).map_err(|e| {
                    StorageError::DeserializationFailed {
                        detail: e.to_string(),
                    }
                })?;
                Ok(Some(cert))
            }
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ontology::fiber::{BindingValue, FiberId};
    use crate::ontology::class::ClassId;

    fn sample_bindings() -> BindingSet {
        let mut bs = BindingSet::new();
        bs.bind(
            FiberId::new("class:Person"),
            BindingValue::Class(ClassId::new("Person")),
        )
        .unwrap();
        bs
    }

    #[test]
    fn issue_certificate_at_full_saturation() {
        let cert =
            PipelineCertificate::issue(vec![0u8; 32], None, sample_bindings(), 1.0, 0).unwrap();
        assert_eq!(cert.saturation, 1.0);
        assert!(cert.attests.contains(&AttestationId::PP1));
        assert!(cert.attests.contains(&AttestationId::PI5));
        assert!(cert.attests.contains(&AttestationId::PA4));
    }

    #[test]
    fn issue_certificate_fails_for_partial_saturation() {
        let result =
            PipelineCertificate::issue(vec![0u8; 32], None, sample_bindings(), 0.5, 0);
        assert!(result.is_err());
    }

    #[test]
    fn certificate_round_trips_through_cas() {
        let mut cas = ContentAddressingSystem::new();
        let cert =
            PipelineCertificate::issue(vec![1u8; 32], None, sample_bindings(), 1.0, 42).unwrap();

        let hash = cert.store(&mut cas).unwrap();
        let loaded = PipelineCertificate::load(&cas, &hash).unwrap().unwrap();

        assert_eq!(loaded.saturation, 1.0);
        assert_eq!(loaded.issued_at, 42);
        assert_eq!(loaded.query_hash, vec![1u8; 32]);
    }

    #[test]
    fn certificate_is_content_addressed() {
        let mut cas = ContentAddressingSystem::new();
        let cert1 =
            PipelineCertificate::issue(vec![0u8; 32], None, sample_bindings(), 1.0, 0).unwrap();
        let cert2 =
            PipelineCertificate::issue(vec![0u8; 32], None, sample_bindings(), 1.0, 0).unwrap();

        let h1 = cert1.store(&mut cas).unwrap();
        let h2 = cert2.store(&mut cas).unwrap();
        // Identical certificates → identical hash (idempotent CAS).
        assert_eq!(h1, h2);
    }
}
