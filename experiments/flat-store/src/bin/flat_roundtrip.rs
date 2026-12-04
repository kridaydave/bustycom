//! `flat_roundtrip` — ingest a tree, round-trip its store, print one JSON object.
//!
//! ```text
//! flat_roundtrip <root> [<root>...] [--text] [--allow-refusal]
//! ```
//!
//! Exit 0 when every tree round-tripped with an empty diff, 3 when a diff or a
//! domain check failed, 2 on bad input. `--allow-refusal` makes the ingest's own
//! refusal (the file-id bound) an expected outcome instead of a failure, so a
//! bound can be exercised without turning the gate red.

use std::path::PathBuf;
use std::process::ExitCode;

use flat_store::check_keeping_renders;

fn main() -> ExitCode {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut text = false;
    let mut allow_refusal = false;
    let mut render_dir: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--render" => match args.next() {
                Some(dir) => render_dir = Some(PathBuf::from(dir)),
                None => {
                    println!("{{\"error\":\"--render needs a directory\"}}");
                    return ExitCode::from(2);
                }
            },
            "--text" => text = true,
            "--allow-refusal" => allow_refusal = true,
            "--help" | "-h" => {
                println!("usage: flat_roundtrip <root>... [--text] [--allow-refusal] [--render DIR]");
                return ExitCode::SUCCESS;
            }
            other if other.starts_with('-') => {
                println!("{{\"error\":\"unknown flag {other}\"}}");
                return ExitCode::from(2);
            }
            other => roots.push(PathBuf::from(other)),
        }
    }
    if roots.is_empty() {
        println!("{{\"error\":\"pass at least one source root\"}}");
        return ExitCode::from(2);
    }

    let mut findings = Vec::with_capacity(roots.len());
    let mut failed: Vec<String> = Vec::new();
    let mut refused = 0usize;
    if let Some(dir) = &render_dir {
        if let Err(err) = std::fs::create_dir_all(dir) {
            println!("{{\"error\":\"{} cannot be created: {err}\"}}", dir.display());
            return ExitCode::from(2);
        }
    }
    for root in &roots {
        match check_keeping_renders(root) {
            Ok((finding, renders)) => {
                if let Some(dir) = &render_dir {
                    let name = finding
                        .root
                        .trim_end_matches('/')
                        .rsplit('/')
                        .next()
                        .unwrap_or("store")
                        .to_string();
                    for (suffix, text) in [
                        ("store", &renders.store),
                        ("decoded", &renders.decoded),
                        ("source", &renders.source),
                    ] {
                        let path = dir.join(format!("{name}.{suffix}.txt"));
                        if let Err(err) = std::fs::write(&path, text) {
                            eprintln!("{}: {err}", path.display());
                        }
                    }
                }
                if !finding.ok() {
                    failed.push(root.to_string_lossy().to_string());
                }
                findings.push(finding);
            }
            Err(err) => {
                refused += 1;
                if !allow_refusal {
                    failed.push(root.to_string_lossy().to_string());
                }
                let name = root.to_string_lossy().to_string();
                let mut line = String::from("{\"root\":");
                flat_store::fidelity_json_quote(&mut line, &name);
                line.push_str(",\"refused\":true,\"error\":");
                flat_store::fidelity_json_quote(&mut line, &err);
                line.push('}');
                println!("{line}");
                if text {
                    eprintln!("{name}: refused: {err}");
                }
            }
        }
    }

    let total = findings.len() + refused;
    let ok = failed.is_empty() && total > 0;
    let mut out = String::with_capacity(8192);
    out.push_str("{\"crates\":[");
    for (index, finding) in findings.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&finding.to_json());
    }
    out.push_str("],\"total\":");
    out.push_str(&total.to_string());
    out.push_str(",\"refused\":");
    out.push_str(&refused.to_string());
    out.push_str(",\"failed\":[");
    for (index, name) in failed.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        flat_store::fidelity_json_quote(&mut out, name);
    }
    out.push(']');
    out.push_str(",\"ok\":");
    out.push_str(if ok { "true" } else { "false" });
    out.push('}');
    println!("{out}");

    if text {
        for finding in &findings {
            println!(
                "{:<12} files={:<5} nodes={:<8} defs={:<6} store_diff={} source_diff={} clamped={} ok={}",
                short(&finding.root),
                finding.files,
                finding.hir,
                finding.defs,
                finding.store_diff.differing,
                finding.source_diff.differing,
                finding.span_width_clamped,
                finding.ok()
            );
            for line in &finding.source_diff.lines {
                println!("    {line}");
            }
        }
    }

    if !ok {
        ExitCode::from(3)
    } else {
        ExitCode::SUCCESS
    }
}

fn short(root: &str) -> String {
    let trimmed = root.trim_end_matches('/');
    let name = trimmed.rsplit('/').next().unwrap_or(trimmed);
    let mut out = name.to_string();
    if out.len() > 12 {
        out.truncate(12);
    }
    out
}
