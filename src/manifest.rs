//! Sealed run manifests (the audit unit of this tool).
//!
//! Every artifact directory carries `manifest.json` recording exactly what
//! produced it. This mirrors the determinism contract of oxidize-pdf's own
//! test corpora (T3 pattern): committed manifests pin populations; bytes stay
//! out of git.
//!
//! **v1** (docs/corpus-model.md) additionally seals *who wrote the bytes*:
//! the base `producer` (oxidize-pdf for C1, reportlab for C2), the container
//! `mutation` for defect cells (C3), the `claim` the cell serves, the pinned
//! pagespec path, and the sha256 of `tools/requirements.txt` so a rerun can
//! reproduce the sidecar toolchain. `oracle` became `oracles: [...]` because
//! a sealed run is now judged by qpdf (structure, clean bases) AND the
//! pdfplumber text-layer sidecar (independent extraction truth).
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const SCHEMA: &str = "oxidize-pdf-corpusgen/manifest/v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRef {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceRef {
    /// Content hash of the input pagespec. The pagespec itself is derived data
    /// (rule 1): it is NEVER copied into generated trees or committed here —
    /// `path` records where it lived so `check --oracle` can re-read it.
    pub sha256: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// The tool that wrote the base PDF bytes, before any mutation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Producer {
    pub tool: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OracleCheck {
    pub tool: String,
    pub version: String,
    pub passed: bool,
    /// Raw tool exit code (qpdf: 0 clean, 3 warnings, 2 usage, 4+ structural;
    /// the text oracle returns 0 whenever it ran and records pass/fail in JSON).
    pub exit_code: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub schema: String,
    pub generator: String,
    pub generator_version: String,
    pub cell: String,
    pub cell_version: String,
    /// Corpus-model claim this cell serves (docs/corpus-model.md):
    /// C1 internal consistency, C2 producer robustness, C3 container recovery.
    pub claim: String,
    /// UTC RFC 3339 of the generation run.
    pub created_utc: String,
    /// The fixed logical date pinned into the PDF by the producer so byte
    /// output is reproducible; distinct from `created_utc` (wall clock).
    /// None when the producer pins nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_pdf_date: Option<String>,
    pub source: SourceRef,
    pub producer: Producer,
    /// Deterministic container mutation applied over the faithful base
    /// (defect cells only; embedded content streams stay intact).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mutation: Option<String>,
    /// sha256 of `tools/requirements.txt`: pins the full closure of the
    /// reportlab/pdfplumber sidecar toolchain for reproduction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requirements_sha256: Option<String>,
    pub outputs: Vec<FileRef>,
    /// External oracle results (recorded by `check`). A requested oracle whose
    /// tool is absent makes `check` fail — skipped is never pass (rule 4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub oracles: Vec<OracleCheck>,
}

impl Manifest {
    pub fn write(&self, dir: &Path) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        fs::write(dir.join("manifest.json"), json + "\n")
    }

    pub fn read(dir: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(dir.join("manifest.json"))
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        // Schema gate BEFORE field parsing: an old/new seal must be named as
        // such, not reported as some random missing field.
        let value: serde_json::Value =
            serde_json::from_str(&raw).map_err(|e| format!("invalid manifest: {e}"))?;
        let found = value
            .get("schema")
            .and_then(|s| s.as_str())
            .unwrap_or("<missing>");
        if found != SCHEMA {
            return Err(format!(
                "unsupported manifest schema {found} — re-seal with `wrap` \
                 (this build reads only {SCHEMA})"
            ));
        }
        let doc: Manifest =
            serde_json::from_value(value).map_err(|e| format!("invalid manifest: {e}"))?;
        Ok(doc)
    }

    /// Re-verify every recorded output on disk. Returns the list of problems
    /// (empty = intact).
    pub fn verify_outputs(&self, dir: &Path) -> Vec<String> {
        let mut problems = Vec::new();
        for f in &self.outputs {
            let path = dir.join(&f.path);
            match fs::read(&path) {
                Ok(bytes) => {
                    if bytes.len() as u64 != f.size {
                        problems.push(format!("{}: size mismatch", f.path));
                    } else if hex_sha256(&bytes) != f.sha256 {
                        problems.push(format!("{}: sha256 mismatch", f.path));
                    }
                }
                Err(e) => problems.push(format!("{}: {e}", f.path)),
            }
        }
        problems
    }
}

pub fn hex_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
