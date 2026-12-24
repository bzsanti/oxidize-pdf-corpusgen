//! Deterministic container mutations for the defect axis.
//!
//! A defect cell first builds a faithful page over either base family
//! (`text-page` = oxidize-pdf, `foreign-text-page` = reportlab), then applies
//! one byte-level mutation to the CONTAINER — never to the embedded content
//! streams (font program, image crops stay intact). Each mutation targets a
//! real branch of oxidize-pdf's `recovery` module:
//!
//! | cell id `…-<suffix>` | corruption (oxidize-pdf) | repair strategy        |
//! |----------------------|--------------------------|------------------------|
//! | `missing-eof`        | `MissingEOF`             | `FixStructure`         |
//! | `truncated`          | `TruncatedFile`          | `ExtractContent`       |
//! | `corrupt-xref`       | `CorruptXRef`          | `RebuildXRef`          |
//! | `invalid-header`     | `InvalidHeader`          | `FixStructure`         |
//!
//! Mutations are pure and deterministic: the same input always yields the same
//! output, so sealed manifests remain reproducible.

/// A container malformation to inject, mapped to the oxidize-pdf recovery branch
/// it stresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Defect {
    /// Strip the trailing `startxref … %%EOF` block.
    MissingEof,
    /// Remove a fixed number of bytes from the end (mid-trailer cut).
    Truncated,
    /// Make the `startxref` offset point somewhere invalid.
    CorruptXref,
    /// Break the `%PDF-` magic signature.
    InvalidHeader,
}

impl Defect {
    /// The cell-id suffix this defect is known by (sealed in the manifest).
    pub fn suffix(&self) -> &'static str {
        match self {
            Defect::MissingEof => "missing-eof",
            Defect::Truncated => "truncated",
            Defect::CorruptXref => "corrupt-xref",
            Defect::InvalidHeader => "invalid-header",
        }
    }

    /// Resolve a `"<base>-<suffix>"` cell id over any faithful-base family
    /// (text-page, foreign-text-page, …), returning the base it mutates.
    /// The C3 axis must be reproducible on every base producer, never on one.
    pub fn from_cell<'a>(cell_id: &str, bases: &'a [&'a str]) -> Option<(&'a str, Defect)> {
        for d in [
            Defect::MissingEof,
            Defect::Truncated,
            Defect::CorruptXref,
            Defect::InvalidHeader,
        ] {
            if let Some(rest) = cell_id.strip_suffix(&format!("-{}", d.suffix())) {
                let base = bases.iter().find(|b| **b == rest).copied()?;
                return Some((base, d));
            }
        }
        None
    }

    /// Apply the mutation to a clean PDF, returning the malformed bytes.
    pub fn apply(&self, clean: &[u8]) -> Vec<u8> {
        match self {
            Defect::InvalidHeader => invalid_header(clean),
            Defect::MissingEof => missing_eof(clean),
            Defect::Truncated => truncated(clean),
            Defect::CorruptXref => corrupt_xref(clean),
        }
    }
}

fn invalid_header(clean: &[u8]) -> Vec<u8> {
    let mut out = clean.to_vec();
    // Corrupt the signature: "%PDF" -> "%PDx" at offset 2, keeping length.
    if out.len() >= 4 && out.starts_with(b"%PDF") {
        out[3] = b'x';
    }
    out
}

fn missing_eof(clean: &[u8]) -> Vec<u8> {
    match rfind(clean, b"%%EOF") {
        Some(i) => clean[..i].to_vec(),
        None => clean.to_vec(),
    }
}

fn truncated(clean: &[u8]) -> Vec<u8> {
    // Cut a fixed tail (removes the trailer / startxref / %%EOF entirely).
    const CUT: usize = 40;
    if clean.len() > CUT {
        clean[..clean.len() - CUT].to_vec()
    } else {
        clean.to_vec()
    }
}

fn corrupt_xref(clean: &[u8]) -> Vec<u8> {
    let mut out = clean.to_vec();
    // Find the last "startxref" and rewrite its numeric offset to a bogus value
    // that does not land on a real xref/trailer, forcing RebuildXRef recovery.
    if let Some(k) = rfind(&out, b"startxref") {
        let mut i = k + b"startxref".len();
        while i < out.len() && (out[i] as char).is_whitespace() {
            i += 1;
        }
        let start = i;
        while i < out.len() && (out[i] as char).is_ascii_digit() {
            i += 1;
        }
        if i > start {
            // Replace the digits with a single '1' followed by spaces to keep size.
            let span = i - start;
            out[start] = b'1';
            for b in out[start + 1..start + span].iter_mut() {
                *b = b' ';
            }
        }
    }
    out
}

fn rfind(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    (0..=hay.len() - needle.len())
        .rev()
        .find(|&i| &hay[i..i + needle.len()] == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    // A minimal well-formed PDF stand-in (structure, not a real render).
    fn clean_pdf() -> Vec<u8> {
        let mut v = b"%PDF-1.7\n".to_vec();
        v.extend_from_slice(b"1 0 obj\n<< /Type /Catalog >>\nendobj\n");
        v.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \n");
        v.extend_from_slice(b"trailer\n<< /Size 1 /Root 1 0 R >>\n");
        v.extend_from_slice(b"startxref\n15\n%%EOF\n");
        v
    }

    #[test]
    fn invalid_header_breaks_signature() {
        let d = Defect::InvalidHeader.apply(&clean_pdf());
        assert!(d.starts_with(b"%PDx"));
        assert!(!d.starts_with(b"%PDF"));
    }

    #[test]
    fn missing_eof_removes_trailing_marker() {
        let d = Defect::MissingEof.apply(&clean_pdf());
        assert!(!d.windows(5).any(|w| w == b"%%EOF"));
        assert!(d.starts_with(b"%PDF")); // header + content intact
    }

    #[test]
    fn truncated_shortens_and_drops_eof() {
        let c = clean_pdf();
        let d = Defect::Truncated.apply(&c);
        assert!(d.len() < c.len());
        assert!(!d.windows(5).any(|w| w == b"%%EOF"));
    }

    #[test]
    fn corrupt_xref_moves_startxref_offset() {
        let c = clean_pdf();
        let d = Defect::CorruptXref.apply(&c);
        // startxref offset was "15"; now begins with a different digit run.
        assert_ne!(c, d);
        assert!(d.windows(b"startxref".len()).any(|w| w == b"startxref"));
    }

    #[test]
    fn cell_id_resolution_covers_every_base_family() {
        use crate::cells::BASE_IDS;
        for base in BASE_IDS {
            for (suffix, defect) in [
                ("missing-eof", Defect::MissingEof),
                ("truncated", Defect::Truncated),
                ("corrupt-xref", Defect::CorruptXref),
                ("invalid-header", Defect::InvalidHeader),
            ] {
                let id = format!("{base}-{suffix}");
                let (b, d) =
                    Defect::from_cell(&id, BASE_IDS).unwrap_or_else(|| panic!("{id} must resolve"));
                assert_eq!(b, *base);
                assert_eq!(d, defect);
                assert_eq!(d.suffix(), suffix);
            }
            // the faithful base itself is not a defect cell
            assert!(Defect::from_cell(base, BASE_IDS).is_none());
        }
        assert!(Defect::from_cell("text-page-nope", BASE_IDS).is_none());
        assert!(Defect::from_cell("unknown-page-truncated", BASE_IDS).is_none());
        let c = clean_pdf();
        assert_eq!(Defect::MissingEof.apply(&c), Defect::MissingEof.apply(&c));
    }
}
