//! corpusgen — deterministic PDF corpus factory (companion to oxidize-pdf).
//!
//! CLI:
//!   corpusgen cells
//!   corpusgen wrap <cell-id> <input> <output-dir>
//!   corpusgen check <output-dir> [--qpdf] [--oracle]
use oxidize_pdf_corpusgen::cells;
use oxidize_pdf_corpusgen::manifest::{
    hex_sha256, FileRef, Manifest, OracleCheck, SourceRef, SCHEMA,
};
use std::{env, fs, path::Path, path::PathBuf, process::ExitCode};

fn usage() -> ! {
    eprintln!(
        "usage:\n  \
         corpusgen cells\n  \
         corpusgen wrap <cell-id> <input> <output-dir>\n  \
         corpusgen check <output-dir> [--qpdf] [--oracle]"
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
                    "[{}] {} v{} accepts[{}] — {}",
                    cell.claim,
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
            if args.len() < 2 {
                usage()
            }
            let mut flags = CheckFlags::default();
            for a in &args[2..] {
                match a.as_str() {
                    "--qpdf" => flags.qpdf = true,
                    "--oracle" => flags.oracle = true,
                    _ => usage(),
                }
            }
            check(PathBuf::from(&args[1]), flags)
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
    let artifact = cells::generate(cell, &source)?;
    let pdf = artifact.bytes;

    fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let artifact_name = "document.pdf";
    fs::write(out_dir.join(artifact_name), &pdf).map_err(|e| e.to_string())?;

    // Seal the pagespec where it lives (rule 1: never copy it into the tree);
    // `check --oracle` re-reads it by this path.
    let source_path = input.canonicalize().ok().map(|p| p.display().to_string());

    let manifest = Manifest {
        schema: SCHEMA.to_string(),
        generator: env!("CARGO_PKG_NAME").to_string(),
        generator_version: env!("CARGO_PKG_VERSION").to_string(),
        cell: cell.id.to_string(),
        cell_version: cell.version.to_string(),
        claim: cell.claim.to_string(),
        created_utc: chrono::Utc::now().to_rfc3339(),
        pinned_pdf_date: Some(artifact.pinned_pdf_date.to_string()),
        source: SourceRef {
            sha256: hex_sha256(&source),
            size: source.len() as u64,
            path: source_path,
        },
        producer: artifact.producer,
        mutation: artifact.mutation,
        requirements_sha256: cells::requirements_sha256(),
        outputs: vec![FileRef {
            path: artifact_name.to_string(),
            size: pdf.len() as u64,
            sha256: hex_sha256(&pdf),
        }],
        oracles: vec![],
    };
    manifest
        .write(&out_dir)
        .map_err(|e| format!("manifest: {e}"))?;
    println!(
        "wrapped {} -> {}/{} (cell {} v{}, claim {}, producer {} {}, source sha256 {})",
        input.display(),
        out_dir.display(),
        artifact_name,
        manifest.cell,
        manifest.cell_version,
        manifest.claim,
        manifest.producer.tool,
        manifest.producer.version,
        &manifest.source.sha256[..16]
    );
    Ok(())
}

#[derive(Default)]
struct CheckFlags {
    qpdf: bool,
    oracle: bool,
}

fn check(out_dir: PathBuf, flags: CheckFlags) -> Result<(), String> {
    let mut doc = Manifest::read(&out_dir)?;
    let problems = doc.verify_outputs(&out_dir);
    if !problems.is_empty() {
        return Err(problems.join("; "));
    }
    let pdf_path = out_dir.join(&doc.outputs[0].path);
    // Defect cells (C3) intentionally carry broken containers: oracles record
    // what they see, and acceptance is scored by the oxidize-pdf benchmark, not
    // gated here. Clean bases must pass every oracle they claim.
    let is_defect = doc.mutation.is_some();

    if flags.qpdf {
        run_qpdf(&mut doc, &pdf_path)?;
    }
    if flags.oracle {
        run_text_oracle(&mut doc, &pdf_path)?;
    }
    doc.write(&out_dir).map_err(|e| e.to_string())?;

    if is_defect {
        println!(
            "{}: {} output(s) intact (cell {} v{}, claim {} {}, oracles recorded \
             — acceptance is scored by the oxidize-pdf benchmark)",
            out_dir.display(),
            doc.outputs.len(),
            doc.cell,
            doc.cell_version,
            doc.claim,
            doc.mutation.as_deref().unwrap_or(""),
        );
        return Ok(());
    }
    if let Some(failed) = doc.oracles.iter().find(|o| !o.passed) {
        return Err(format!(
            "oracle {} did not pass: {}",
            failed.tool,
            failed.detail.as_deref().unwrap_or("see exit code")
        ));
    }
    println!(
        "{}: {} output(s) intact (cell {} v{}, claim {}, source {})",
        out_dir.display(),
        doc.outputs.len(),
        doc.cell,
        doc.cell_version,
        doc.claim,
        &doc.source.sha256[..16]
    );
    Ok(())
}

/// Structural oracle: qpdf over the whole file (clean bases only — it is
/// lenient by design on defect cells, see README rule 4 note).
fn run_qpdf(doc: &mut Manifest, pdf: &Path) -> Result<(), String> {
    let probe = std::process::Command::new("qpdf").arg("--version").output();
    let version = match probe {
        Ok(o) if o.status.success() => {
            let raw = String::from_utf8_lossy(&o.stdout);
            raw.lines().next().unwrap_or("").trim().to_string()
        }
        _ => {
            return Err(
                "qpdf oracle requested but the tool is unavailable — a skipped \
                 oracle is never a pass (rule 4)"
                    .to_string(),
            )
        }
    };
    let check = std::process::Command::new("qpdf")
        .args(["--check"])
        .arg(pdf)
        .output()
        .map_err(|e| format!("qpdf: {e}"))?;
    // qpdf exit codes: 0 = clean, 3 = warnings but structurally valid.
    let code = check.status.code().unwrap_or(-1);
    let passed = matches!(code, 0 | 3);
    let detail = if passed {
        None
    } else {
        let err = String::from_utf8_lossy(&check.stderr);
        Some(
            err.trim()
                .lines()
                .last()
                .unwrap_or("qpdf failure")
                .to_string(),
        )
    };
    println!(
        "qpdf --check: {} (exit {code})",
        if passed { "pass" } else { "FAIL" }
    );
    doc.oracles.retain(|o| o.tool != "qpdf");
    doc.oracles.push(OracleCheck {
        tool: "qpdf".into(),
        version,
        passed,
        exit_code: code,
        detail,
    });
    Ok(())
}

/// Text-layer oracle (pdfplumber sidecar): re-derives the pagespec's visible
/// content independently of BOTH writers, on the sealed bytes. This is the
/// corpus's third-party extraction truth; the library under test never grades
/// it. Absent venv/pagespec fails the check — skipped is never pass (rule 4).
fn run_text_oracle(doc: &mut Manifest, pdf: &Path) -> Result<(), String> {
    let python = cells::venv_python().ok_or_else(|| {
        "text oracle requested but the pinned venv is absent — run `bash tools/setup.sh`"
            .to_string()
    })?;
    let spec_path = doc
        .source
        .path
        .as_deref()
        .ok_or("manifest records no pagespec path — re-seal with this build")?;
    if !PathBuf::from(spec_path).is_file() {
        return Err(format!("sealed pagespec not found at {spec_path}"));
    }

    let out = std::process::Command::new(&python)
        .arg(cells::repo_path("tools/oracle_pdfplumber.py"))
        .arg(pdf)
        .arg(spec_path)
        .output()
        .map_err(|e| format!("oracle sidecar: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "text oracle could not run (exit {:?}): {}",
            out.status.code(),
            err.trim().lines().last().unwrap_or("no stderr")
        ));
    }
    let verdict: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("oracle verdict unparseable: {e}"))?;
    let passed = verdict["passed"]
        .as_bool()
        .ok_or("oracle verdict missing 'passed'")?;
    let detail = verdict["detail"].as_str().map(str::to_string);
    println!(
        "pdfplumber text oracle: {}{}",
        if passed { "pass" } else { "FAIL" },
        detail
            .as_deref()
            .map(|d| format!(" — {d}"))
            .unwrap_or_default()
    );
    doc.oracles.retain(|o| o.tool != "pdfplumber");
    doc.oracles.push(OracleCheck {
        tool: "pdfplumber".into(),
        version: format!(
            "{} (engine {})",
            verdict["version"].as_str().unwrap_or("?"),
            verdict["engine"].as_str().unwrap_or("?")
        ),
        passed,
        exit_code: 0,
        detail,
    });
    Ok(())
}
