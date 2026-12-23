//! corpusgen — deterministic PDF corpus factory (companion to oxidize-pdf).
//!
//! CLI:
//!   corpusgen cells
//!   corpusgen wrap <cell-id> <input-image> <output-dir>
//!   corpusgen check <output-dir> [--qpdf]
use oxidize_pdf_corpusgen::manifest::{hex_sha256, FileRef, Manifest, OracleCheck, SourceRef};
use oxidize_pdf_corpusgen::{cells, manifest};
use std::{env, fs, path::PathBuf, process::ExitCode};

fn usage() -> ! {
    eprintln!(
        "usage:\n  \
         corpusgen cells\n  \
         corpusgen wrap <cell-id> <input-image> <output-dir>\n  \
         corpusgen check <output-dir> [--qpdf]"
    );
    std::process::exit(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(command) = args.first().map(String::as_str) else {
        usage()
    };
    let result = match command {
        "cells" => {
            for cell in cells::CELLS {
                println!(
                    "{} v{} accepts[{}] — {}",
                    cell.id,
                    cell.version,
                    cell.accepts.join(","),
                    cell.justification
                );
            }
            Ok(())
        }
        "wrap" => {
            if args.len() != 4 {
                usage()
            }
            wrap(&args[1], PathBuf::from(&args[2]), PathBuf::from(&args[3]))
        }
        "check" => {
            if args.len() < 2 || args.len() > 3 {
                usage()
            }
            check(PathBuf::from(&args[1]), args.len() == 3)
        }
        _ => usage(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn wrap(cell_id: &str, input: PathBuf, out_dir: PathBuf) -> Result<(), String> {
    let cell = cells::lookup(cell_id).ok_or_else(|| {
        format!(
            "unknown cell '{cell_id}' (implemented: {list:?})",
            list = cells::CELLS.iter().map(|c| c.id).collect::<Vec<_>>()
        )
    })?;
    let source = fs::read(&input).map_err(|e| format!("{}: {e}", input.display()))?;
    let pdf = cells::generate(cell, &source)?;

    fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let artifact = "document.pdf";
    fs::write(out_dir.join(artifact), &pdf).map_err(|e| e.to_string())?;

    let manifest = Manifest {
        schema: manifest::SCHEMA.to_string(),
        generator: env!("CARGO_PKG_NAME").to_string(),
        generator_version: env!("CARGO_PKG_VERSION").to_string(),
        cell: cell.id.to_string(),
        cell_version: cell.version.to_string(),
        created_utc: chrono::Utc::now().to_rfc3339(),
        pinned_pdf_date: cells::PINNED_PDF_DATE.to_string(),
        source: SourceRef {
            sha256: hex_sha256(&source),
            size: source.len() as u64,
        },
        outputs: vec![FileRef {
            path: artifact.to_string(),
            size: pdf.len() as u64,
            sha256: hex_sha256(&pdf),
        }],
        oracle: None,
    };
    manifest
        .write(&out_dir)
        .map_err(|e| format!("manifest: {e}"))?;
    println!(
        "wrapped {} -> {}/{} (source sha256 {})",
        input.display(),
        out_dir.display(),
        artifact,
        &manifest.source.sha256[..16]
    );
    Ok(())
}

fn check(out_dir: PathBuf, with_qpdf: bool) -> Result<(), String> {
    let mut doc = Manifest::read(&out_dir)?;
    let problems = doc.verify_outputs(&out_dir);
    if !problems.is_empty() {
        return Err(problems.join("; "));
    }
    if with_qpdf {
        // External oracle: the generator never certifies its own output.
        let probe = std::process::Command::new("qpdf").arg("--version").output();
        let version = match probe {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
            _ => {
                println!("qpdf not available: oracle SKIPPED (never a pass)");
                return Ok(());
            }
        };
        let file = out_dir.join(&doc.outputs[0].path);
        let check = std::process::Command::new("qpdf")
            .args(["--check"])
            .arg(&file)
            .output()
            .map_err(|e| format!("qpdf: {e}"))?;
        // qpdf exit codes: 0 = clean, 3 = warnings but structurally valid.
        let code = check.status.code().unwrap_or(-1);
        doc.oracle = Some(OracleCheck {
            tool: "qpdf".into(),
            version,
            passed: matches!(code, 0 | 3),
            exit_code: code,
        });
        doc.write(&out_dir).map_err(|e| e.to_string())?;
        if !doc.oracle.as_ref().is_some_and(|o| o.passed) {
            let detail = String::from_utf8_lossy(&check.stderr);
            return Err(format!(
                "qpdf --check failed, exit {code}: {}",
                detail.trim().lines().last().unwrap_or("")
            ));
        }
        println!("qpdf --check: pass (exit {code})");
    }
    println!(
        "{}: {} output(s) intact (cell {} v{}, source {})",
        out_dir.display(),
        doc.outputs.len(),
        doc.cell,
        doc.cell_version,
        &doc.source.sha256[..16]
    );
    Ok(())
}
