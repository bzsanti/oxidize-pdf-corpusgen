//! The normalized page specification — the license-neutral contract between a
//! corpus extractor and the cells.
//!
//! A cell consumes a `PageSpec` (a document's *known* text + layout), never a
//! raw corpus format or third-party image bytes. That keeps the generator free
//! of corpus codecs and parquet/arrow dependencies, and makes provenance
//! explicit: the same `PageSpec` shape is produced from SROIE, CORD or
//! OmniDocBench by a thin dev-side extractor, and the cell only sees content
//! whose ground truth already exists (README rules 1 and 2).
//!
//! Coordinates mirror the common convention in these datasets (top-left origin,
//! pixels): a `bbox` is `[x0, y0, x1, y1]` with `y` increasing downwards. The
//! cell converts to PDF user space (bottom-left origin) when placing text.
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct PageSpec {
    /// Page width in image pixels (used directly as PDF points; container-level
    /// fidelity is not the measurement, the content layer is).
    pub width: f64,
    /// Page height in image pixels.
    pub height: f64,
    /// Text-bearing blocks. Empty is rejected: a page with no content exercises
    /// no extraction and would be a repeat of the retired image-only cell.
    pub blocks: Vec<TextBlock>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TextBlock {
    /// The exact text this region should extract to (ground truth).
    pub text: String,
    /// `[x0, y0, x1, y1]`, top-left origin, image pixels.
    pub bbox: [f64; 4],
    /// Optional dataset category (e.g. word/line/title/total) for later,
    /// structure-aware cells. Unused by the v0 text placement.
    #[serde(default)]
    pub category: Option<String>,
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
