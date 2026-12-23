//! Dev-only: extract one OmniDocBench v1.6 GT page into a faithful pagespec v1.
//!
//!   cargo run --release --example omnidoc_pagespec -- <OmniDocBench.json> <page_index> <out.json>
//!
//! Reads the pinned OmniDocBench annotation (already materialized under the
//! oxidize-pdf sibling repo — never re-downloaded here) and distills the chosen
//! page into `oxidize_pdf_corpusgen::pagespec::PageSpec`, dropping `ignore`d
//! blocks and ordering by `order`. Output is DERIVED DATA of the third-party
//! corpus (README rule 1): write it outside the repository.
use oxidize_pdf_corpusgen::pagespec::{Block, Kind, PageSpec};
use serde_json::Value;
use std::{env, fs};

fn kind_of(ct: &str) -> Kind {
    match ct {
        "title" => Kind::Title,
        "text_block" | "code_txt" | "list_group" => Kind::Text,
        "header" => Kind::Header,
        "footer" => Kind::Footer,
        "figure_caption" | "table_caption" | "equation_caption" => Kind::Caption,
        "figure" => Kind::Figure,
        "table" => Kind::Table,
        "equation_isolated" | "equation_interline" => Kind::Equation,
        "page_number" => Kind::PageNumber,
        "table_footnote" | "page_footnote" | "figure_footnote" => Kind::Footnote,
        "reference" => Kind::Reference,
        _ => Kind::Other,
    }
}

/// Axis-aligned envelope of an 8-float polygon [x0,y0,..,x3,y3].
fn envelope(poly: &Value) -> Option<[f64; 4]> {
    let xs = poly.as_array()?;
    if xs.len() < 6 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for pair in xs.chunks(2) {
        if pair.len() != 2 {
            continue;
        }
        let x = pair[0].as_f64()?;
        let y = pair[1].as_f64()?;
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    Some([x0, y0, x1, y1])
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let path = args
        .next()
        .expect("usage: omnidoc_pagespec <json> <page_index> <out.json>");
    let idx: usize = args.next().map(|s| s.parse()).transpose()?.unwrap_or(0);
    let out = args.next().expect("missing <out.json>");

    let doc: Vec<Value> = serde_json::from_slice(&fs::read(&path)?)?;
    let rec = doc.get(idx).ok_or("page index out of range")?;
    let info = &rec["page_info"];
    let width = info["width"].as_f64().ok_or("no width")?;
    let height = info["height"].as_f64().ok_or("no height")?;
    let page_id = info["image_path"].as_str().unwrap_or("page").to_string();
    let language = info["page_attribute"]["language"]
        .as_str()
        .map(|s| s.to_string());

    let mut blocks: Vec<Block> = Vec::new();
    for b in rec["layout_dets"].as_array().unwrap_or(&Vec::new()) {
        if b["ignore"].as_bool().unwrap_or(false) {
            continue;
        }
        let Some(bbox) = envelope(&b["poly"]) else {
            continue;
        };
        let poly = b["poly"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default();
        let kind = kind_of(b["category_type"].as_str().unwrap_or(""));
        let block = Block {
            order: b["order"].as_i64().unwrap_or(i64::MAX),
            kind,
            bbox,
            poly,
            text: b["text"].as_str().map(|s| s.to_string()),
            html: b["html"].as_str().map(|s| s.to_string()),
            latex: b["latex"].as_str().map(|s| s.to_string()),
        };
        // Keep a block if it carries content, or is a figure/equation whose
        // region will be reconstructed as an image crop.
        let visual = matches!(kind, Kind::Figure);
        if !visual && block.text.is_none() && block.html.is_none() && block.latex.is_none() {
            continue;
        }
        blocks.push(block);
    }
    blocks.sort_by_key(|b| b.order);
    if blocks.is_empty() {
        return Err(format!("page {idx} has no content-bearing blocks").into());
    }

    let spec = PageSpec {
        page_id,
        width,
        height,
        language,
        blocks,
    };
    fs::write(&out, serde_json::to_vec_pretty(&spec)?)?;
    let kinds: Vec<String> = spec
        .blocks
        .iter()
        .map(|b| serde_json::to_string(&b.kind).unwrap_or_default())
        .collect();
    println!("{} -> {} blocks ({out})", spec.page_id, spec.blocks.len());
    println!("kinds: {:?}", kinds);
    Ok(())
}
