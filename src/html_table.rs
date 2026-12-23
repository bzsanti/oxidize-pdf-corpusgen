//! Minimal, dependency-free parser for the simple HTML tables OmniDocBench
//! ships per table block (e.g. `<table border="1"><tr><th>a</th>…</tr>…`).
//!
//! Scope: only the grid structure that matters for rebuilding a real PDF table —
//! rows, header cells, and `colspan`/`rowspan`. All styling, nesting beyond a
//! single cell, and CSS are ignored; their text is still captured. This keeps a
//! third-party HTML parser (`html5ever`/`scraper`) out of the generator.
//!
//! The output is a plain grid the `text-page` cell maps onto
//! `oxidize_pdf::text::{Table, TableCell}` (rows, `with_colspan`, `set_rowspan`,
//! header row). It is corpus-neutral: any `html` with the same shape parses.
//!
//! This module is intentionally strict-what-it-see: it never panics on malformed
//! input; unterminated cells/rows are closed at the next boundary.

/// One parsed table: a list of rows, each a list of cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlTable {
    pub rows: Vec<HtmlRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlRow {
    pub cells: Vec<HtmlCell>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlCell {
    pub text: String,
    pub colspan: usize,
    pub rowspan: usize,
    pub header: bool,
}

impl HtmlTable {
    /// True if the parse produced no rows.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Largest effective column count across rows (sum of `colspan` per row),
    /// used to size an equal-width PDF table.
    pub fn num_columns(&self) -> usize {
        self.rows
            .iter()
            .map(|r| r.cells.iter().map(|c| c.colspan.max(1)).sum())
            .max()
            .unwrap_or(0)
    }
}

/// Parse an HTML table fragment into a grid. Never fails; garbage yields an
/// empty table.
pub fn parse(html: &str) -> HtmlTable {
    let mut rows: Vec<HtmlRow> = Vec::new();
    let mut cur_row: Vec<HtmlCell> = Vec::new();
    let mut have_row = false;

    // Cell-under-construction state.
    let mut in_cell = false;
    let mut cell_text = String::new();
    let mut cell_span = (1usize, 1usize);
    let mut cell_header = false;

    let close_cell = |in_cell: &mut bool,
                      cell_text: &mut String,
                      cell_span: &(usize, usize),
                      cell_header: &mut bool,
                      cur_row: &mut Vec<HtmlCell>| {
        if *in_cell {
            let (colspan, rowspan) = *cell_span;
            cur_row.push(HtmlCell {
                text: normalize(&decode_entities(cell_text.trim())),
                colspan: colspan.max(1),
                rowspan: rowspan.max(1),
                header: *cell_header,
            });
            cell_text.clear();
            *in_cell = false;
        }
    };
    let close_row = |cur_row: &mut Vec<HtmlCell>, rows: &mut Vec<HtmlRow>, have_row: &mut bool| {
        if *have_row {
            rows.push(HtmlRow {
                cells: std::mem::take(cur_row),
            });
            *have_row = false;
        }
    };

    let mut chars = html.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '<' {
            if in_cell {
                cell_text.push(c);
            }
            continue;
        }
        // Read the tag body up to '>'.
        let mut tag = String::new();
        while let Some(&nc) = chars.peek() {
            if nc == '>' {
                chars.next();
                break;
            }
            tag.push(nc);
            chars.next();
        }
        let tag = tag.trim();
        let is_close = tag.starts_with('/');
        let self_closing = tag.ends_with('/');
        let body = tag
            .trim()
            .trim_start_matches('/')
            .trim_end_matches('/')
            .trim();
        let (name, attrs) = match body.find(char::is_whitespace) {
            Some(i) => (body[..i].to_ascii_lowercase(), &body[i..]),
            None => (body.to_ascii_lowercase(), ""),
        };

        match name.as_str() {
            "tr" => {
                // A new row boundary closes whatever cell/row is open, whether
                // this is <tr> or </tr>.
                close_cell(
                    &mut in_cell,
                    &mut cell_text,
                    &cell_span,
                    &mut cell_header,
                    &mut cur_row,
                );
                close_row(&mut cur_row, &mut rows, &mut have_row);
                if !is_close && !self_closing {
                    have_row = true;
                }
            }
            "td" | "th" => {
                close_cell(
                    &mut in_cell,
                    &mut cell_text,
                    &cell_span,
                    &mut cell_header,
                    &mut cur_row,
                );
                if !is_close {
                    have_row = true; // a cell implies a row even if <tr> was implicit
                }
                if !is_close && !self_closing {
                    in_cell = true;
                    cell_header = name == "th";
                    cell_span = attr_span(attrs);
                }
            }
            "table" if is_close => {
                close_cell(
                    &mut in_cell,
                    &mut cell_text,
                    &cell_span,
                    &mut cell_header,
                    &mut cur_row,
                );
                close_row(&mut cur_row, &mut rows, &mut have_row);
            }
            "br" if in_cell => {
                cell_text.push(' ');
            }
            _ => {} // other tags: text still accumulates; structure ignored
        }
    }
    // Finalize any open cell/row.
    close_cell(
        &mut in_cell,
        &mut cell_text,
        &cell_span,
        &mut cell_header,
        &mut cur_row,
    );
    close_row(&mut cur_row, &mut rows, &mut have_row);

    HtmlTable { rows }
}

/// Extract (colspan, rowspan) from the remaining attribute slice.
fn attr_span(attrs: &str) -> (usize, usize) {
    let mut span = (1usize, 1usize);
    for tok in attrs.split_whitespace() {
        let mut parts = tok.splitn(2, '=');
        let key = parts
            .next()
            .unwrap_or("")
            .trim_matches(['"', '\''].as_ref())
            .to_ascii_lowercase();
        let val = parts
            .next()
            .unwrap_or("")
            .trim_matches(['"', '\''].as_ref());
        let v = val.parse::<usize>().ok();
        match key.as_str() {
            "colspan" => span.0 = v.unwrap_or(1),
            "rowspan" => span.1 = v.unwrap_or(1),
            _ => {}
        }
    }
    span
}

/// Collapse internal whitespace runs to single spaces and trim.
fn normalize(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Decode the handful of entities that appear in these table cells.
fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        if let Some(semi) = after.find(';') {
            let ent = &after[..semi];
            let decoded = match ent {
                "amp" => Some("&".to_string()),
                "lt" => Some("<".to_string()),
                "gt" => Some(">".to_string()),
                "quot" => Some("\"".to_string()),
                "apos" => Some("'".to_string()),
                "nbsp" => Some(" ".to_string()),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                    u32::from_str_radix(&ent[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                        .map(|c| c.to_string())
                }
                _ if ent.starts_with('#') => ent[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string()),
                _ => None,
            };
            if let Some(d) = decoded {
                out.push_str(&d);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(t: &HtmlTable) -> Vec<Vec<&str>> {
        t.rows
            .iter()
            .map(|r| r.cells.iter().map(|c| c.text.as_str()).collect())
            .collect()
    }

    #[test]
    fn simple_grid() {
        let t = parse(
            "<table border=1><tr><td>a</td><td>b</td></tr><tr><td>c</td><td>d</td></tr></table>",
        );
        assert_eq!(t.rows.len(), 2);
        assert_eq!(texts(&t), vec![vec!["a", "b"], vec!["c", "d"]]);
        assert_eq!(t.num_columns(), 2);
    }

    #[test]
    fn header_cells_marked() {
        let t =
            parse("<table><tr><th>H1</th><th>H2</th></tr><tr><td>1</td><td>2</td></tr></table>");
        assert!(t.rows[0].cells.iter().all(|c| c.header));
        assert!(t.rows[1].cells.iter().all(|c| !c.header));
    }

    #[test]
    fn colspan_rowspan_parsed() {
        let t = parse("<table><tr><td colspan=\"3\">wide</td></tr><tr><td rowspan=2 tall>x</td><td>y</td></tr></table>");
        assert_eq!(t.rows[0].cells[0].colspan, 3);
        assert_eq!(t.rows[1].cells[0].rowspan, 2);
        // colspan widens the effective column count.
        assert_eq!(t.num_columns(), 3);
    }

    #[test]
    fn entities_and_nested_text_normalized() {
        let t = parse("<td>A &amp; B<span>inner</span><br>next &lt;tag&gt;</td>");
        assert_eq!(t.rows[0].cells[0].text, "A & Binner next <tag>");
    }

    #[test]
    fn implicit_and_unterminated_rows() {
        // no <table>, cell left open at end
        let t = parse("<tr><td>one<td>two");
        assert_eq!(texts(&t), vec![vec!["one", "two"]]);
    }

    #[test]
    fn garbage_is_empty_not_panic() {
        assert!(parse("no table here").is_empty());
        assert!(parse("<table><tr><td>a</td></tr>").rows.len() == 1); // unclosed table still yields the row
    }
}
