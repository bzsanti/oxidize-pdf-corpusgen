//! Sealed run manifests (the audit unit of this tool).
//!
//! Every artifact directory carries `manifest.json` recording exactly what
//! produced it. This mirrors the determinism contract of oxidize-pdf's own
//! test corpora (T3 pattern): committed manifests pin populations; bytes stay
//! out of git.
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const SCHEMA: &str = "oxidize-pdf-corpusgen/manifest/v0";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRef {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceRef {
    /// Content hash of the input image. The input itself is NEVER copied into
    /// generated trees or committed here: it belongs to a third-party corpus
    /// with its own license (see README, "The code is MIT; the outputs are
    /// not").
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OracleCheck {
    pub tool: String,
    pub version: String,
    pub passed: bool,
    /// Raw tool exit code (qpdf: 0 clean, 3 warnings, 2 usage, 4+ structural).
    pub exit_code: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub schema: String,
    pub generator: String,
    pub generator_version: String,
    pub cell: String,
    pub cell_version: String,
    /// UTC RFC 3339 of the generation run.
    pub created_utc: String,
    /// The fixed logical date pinned into the PDF metadata so byte output is
    /// reproducible; distinct from `created_utc` (wall clock of the run).
    pub pinned_pdf_date: String,
    pub source: SourceRef,
    pub outputs: Vec<FileRef>,
    /// External oracle results (qpdf etc.). Absent tool = skipped, never
    /// faked as pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oracle: Option<OracleCheck>,
}

impl Manifest {
    pub fn write(&self, dir: &Path) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        fs::write(dir.join("manifest.json"), json + "\n")
    }

    pub fn read(dir: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(dir.join("manifest.json"))
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        let doc: Manifest =
            serde_json::from_str(&raw).map_err(|e| format!("invalid manifest: {e}"))?;
        if doc.schema != SCHEMA {
            return Err(format!("unsupported manifest schema: {}", doc.schema));
        }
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
