//! The normalized page specification (v1) — the license-neutral contract
//! between a corpus extractor and the cells.
//!
//! It is a faithful, corpus-agnostic distillation of a real document page:
//! page size, per-block *content* (text / table markup / equation source) and
//! *geometry* (an axis-aligned box plus the original polygon, so skewed scans
//! are not lost), ordered by reading order. Cells consume this, never a raw
//! corpus format or third-party image bytes, so the generator stays free of
//! corpus readers and provenance stays explicit (README rules 1 and 2).
//!
//! Shape mirrors what OmniDocBench v1.6 provides per block: `poly`, `order`,
//! `category_type`, `text`, and for tables an `html`, for equations a `latex`.
//! SROIE/CORD fit the same shape with fewer kinds.
use serde::{Deserialize, Serialize};

/// Block semantics, normalized across corpora. Drives which PDF structure a
/// faithful cell emits (marked-content tag, table build, equation placement).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Title,
    Text,
    Header,
    Footer,
    Caption,
    Figure,
    Table,
    Equation,
    PageNumber,
    Footnote,
    Reference,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Block {
    /// Reading order within the page (lower first).
    pub order: i64,
    pub kind: Kind,
    /// Axis-aligned envelope `[x0, y0, x1, y1]`, top-left origin, page pixels.
    pub bbox: [f64; 4],
    /// Original polygon (8 floats, 4 corners) preserved for skewed/rotated
    /// regions; a faithful cell may use it instead of `bbox`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub poly: Vec<f64>,
    /// Verbatim text content (text-like blocks).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Table markup (HTML) for table blocks — enough to rebuild rows/cells.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    /// Equation source (LaTeX) for equation blocks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latex: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageSpec {
    /// Provenance handle (e.g. OmniDocBench `sample_id` / image basename). It
    /// is an identifier only; the bytes stay in the pinned corpus (rule 1).
    pub page_id: String,
    /// Page width in image pixels (used as PDF points; see cells for scale).
    pub width: f64,
    /// Page height in image pixels.
    pub height: f64,
    /// Primary language, when the corpus records it (drives font selection).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Content blocks, in reading order. Empty is rejected: a page with no
    /// content is the retired image-only failure in disguise.
    pub blocks: Vec<Block>,
}

impl PageSpec {
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        let spec: PageSpec =
            serde_json::from_slice(bytes).map_err(|e| format!("invalid pagespec json: {e}"))?;
        if spec.width <= 0.0 || spec.height <= 0.0 {
            return Err("pagespec needs positive width and height".to_string());
        }
        if spec.blocks.is_empty() {
            return Err("pagespec has no text blocks: nothing to extract".to_string());
        }
        Ok(spec)
    }

    /// Baseline Y (PDF space, bottom-left origin) for a block's lower edge.
    pub(crate) fn baseline_y(&self, bbox: &[f64; 4]) -> f64 {
        let y1 = bbox[3];
        (self.height - y1).max(0.0) + 2.0
    }

    /// Font size from the box height, clamped to a plausible line range.
    pub(crate) fn font_size(bbox: &[f64; 4]) -> f64 {
        let h = (bbox[3] - bbox[1]).max(0.0) * 0.8;
        h.clamp(4.0, 24.0)
    }
}
