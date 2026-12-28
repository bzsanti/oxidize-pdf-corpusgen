//! Approximate single-line layout shared by the clean cells: sanitize GT
//! control characters, collapse logical newlines into one text run (the oracle
//! compares whitespace-normalized text, so reading-order contiguity is what
//! matters), and shrink the font so the run stays inside its available width.
//!
//! Stacking wrapped lines inside narrow/overlapping GT boxes was tested and
//! rejected: third-party extractors interleave them with neighbouring blocks
//! (16 regressions vs 4 fixes on a 120-page + 40-page probe). One text run per
//! block/column preserves the reading order while preventing page/column
//! clipping; `avail_w` is bounded by the block's own bbox width (not just the
//! page right edge) so adjacent columns do not interleave in extraction. The
//! C2 sidecar applies the same rule with exact TTFont metrics.

/// Approximate width of one char in ems for Noto Sans SC.
pub fn char_em(ch: char) -> f64 {
    if ch.is_whitespace() {
        0.30
    } else if ch.is_ascii() {
        if matches!(ch, 'i' | 'l' | 'I' | '.' | ',' | ':' | ';' | '!' | '\'') {
            0.30
        } else if ch.is_uppercase() || matches!(ch, 'm' | 'w' | 'M' | 'W' | '@') {
            0.72
        } else {
            0.52
        }
    } else {
        1.0
    }
}

pub fn approx_width(text: &str, font_size: f64) -> f64 {
    text.chars().map(|c| char_em(c) * font_size).sum()
}

/// Sanitize control characters that third-party extractors recover as NUL and
/// join logical lines with a single space, preserving normalized GT truth.
pub fn single_line(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\t' | '\r' | '\x00' => ' ',
            _ => c,
        })
        .collect::<String>()
        .lines()
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Largest font size ≤ `preferred` (min 0.5) whose single-line text fits
/// `avail_w`; returns the size and the sanitized string.
pub fn fit_single_line(text: &str, avail_w: f64, preferred: f64) -> (f64, String) {
    let clean = single_line(text);
    let avail_w = avail_w.max(10.0);
    let mut fs = preferred.max(0.5);
    while approx_width(&clean, fs) > avail_w && fs > 0.5 {
        fs = (fs * 0.9).max(0.5);
    }
    (fs, clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_tabs_and_joins_lines() {
        assert_eq!(single_line("a\tb\n\rc"), "a b c");
    }

    #[test]
    fn shrinks_font_to_fit_width() {
        let text = "word ".repeat(30);
        let (fs, clean) = fit_single_line(&text, 100.0, 18.0);
        assert!(fs < 18.0);
        assert!(approx_width(&clean, fs) <= 100.0 || fs <= 0.5);
    }
}
