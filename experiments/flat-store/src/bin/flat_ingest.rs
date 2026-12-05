//! `flat_ingest` — ingest a Rust source tree into the flat store and print one
//! JSON object.
//!
//! ```text
//! flat_ingest <root> [--shape path-row|folded] [--query] [--text]
//! ```
//!
//! `--shape folded` ingests the HIR with a path root folded into the expression
//! that holds it, so no path keeps an arena row; `--query` runs the lookup pass
//! over the finished store in this same process, so a peak the instrument reads
//! is ingest + query and not an ingest alone.
//!
//! Every number is a structural count from real source. Nothing here is the HIR
//! rustc builds; see the `unseen` row in the output.

use std::path::PathBuf;
use std::process::ExitCode;

use flat_store::Shape;

fn main() -> ExitCode {
    let mut root = None;
    let mut text = false;
    let mut shape = Shape::PathRow;
    let mut query = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--text" => text = true,
            "--query" => query = true,
            "--shape" => match args.next().as_deref() {
                Some("path-row") => shape = Shape::PathRow,
                Some("folded") => shape = Shape::Folded,
                other => {
                    let got = other.unwrap_or("nothing");
                    println!("{{\"error\":\"--shape takes path-row or folded, got {got}\"}}");
                    return ExitCode::from(2);
                }
            },
            "--help" | "-h" => {
                println!("usage: flat_ingest <root> [--shape path-row|folded] [--query] [--text]");
                return ExitCode::SUCCESS;
            }
            other if other.starts_with('-') => {
                println!("{{\"error\":\"unknown flag {other}\"}}");
                return ExitCode::from(2);
            }
            other => root = Some(PathBuf::from(other)),
        }
    }
    let Some(root) = root else {
        println!("{{\"error\":\"pass a source root\"}}");
        return ExitCode::from(2);
    };

    let measured = flat_store::measure_with_store_shape(&root, shape);
    let (store, report) = match measured {
        Ok(pair) => pair,
        Err(err) => {
            println!("{{\"error\":{}}}", json_string(&err));
            return ExitCode::from(2);
        }
    };
    // The lookup pass runs only when asked for, and before the store is dropped,
    // so the process a sampler watches is the one that does both halves.
    let lookups = if query {
        Some(flat_store::query::run(&store))
    } else {
        None
    };

    if text {
        print_text(&report);
        if let Some(lookups) = &lookups {
            println!(
                "  query: {} defs resolved ({} hits), {} names, {:.1} MB read; \
                 {} spans in file, {} out",
                lookups.defs,
                lookups.def_hits,
                lookups.strings,
                lookups.bytes_read as f64 / 1e6,
                lookups.spans_in_file,
                lookups.spans_out_of_file
            );
        }
    } else {
        match &lookups {
            Some(lookups) => {
                println!("{}", flat_store::query::splice(&report.to_json(), lookups))
            }
            None => println!("{}", report.to_json()),
        }
    }
    ExitCode::SUCCESS
}

fn ratio_of(numerator: u64, denominator: u64) -> f64 {
    if denominator == 0 {
        return 0.0;
    }
    numerator as f64 / denominator as f64
}

fn json_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            ch if ch < '\u{20}' => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn print_text(report: &flat_store::Report) {
    let c = &report.counts;
    println!("{}", report.root);
    println!(
        "  {} files, {} lines, {} source bytes",
        report.files, report.lines, report.source_bytes
    );
    println!(
        "  items {} (adts {} traits {} impls {} mods {} uses {}) preds {}, macro items {}, attrs {}",
        c.items, c.adts, c.traits, c.impls, c.mods, c.uses, c.preds, c.macros, c.attrs
    );
    println!(
        "  fns {} ({} declarations), bodies {}, blocks {}, stmts {}, locals {}, pats {}, tys {}, paths {}",
        c.fns, c.fn_decls, report.bodies, c.blocks, c.stmts, c.locals, c.pats, c.tys, c.paths
    );
    println!(
        "  raw grep: {} `fn` keywords against {} rows + {} hidden + {} comment + {} pointer; \
         {} `let` against {} + {} hidden + {} comment",
        report.raw_fn_keywords,
        c.fns,
        c.hidden_fns,
        report.comment_fns,
        report.fn_ptrs,
        report.raw_lets,
        c.locals,
        c.hidden_lets,
        report.comment_lets
    );
    println!(
        "  nodes {} over {} tokens; {:.1}% of tokens sit inside macro bodies or attributes",
        c.nodes(),
        c.tokens,
        report.unseen_token_share()
    );
    println!(
        "  HIR scaled (capacity x (nodes - paths) / nodes): {:.2} B/line, {:.1} B/node over {} nodes",
        report.hir_bytes_per_line_scaled(),
        report.hir_bytes_per_node_scaled(),
        report.hir_nodes_without_paths()
    );
    println!(
        "  body arenas {:.2} B/line, {:.0} B/body; HIR {:.2} B/line, {:.1} B/node",
        report.body_bytes_per_line(),
        report.body_arena_bytes_per_body(),
        report.hir_bytes_per_line(),
        report.hir_bytes_per_node()
    );
    println!(
        "  type arena {:.2} B/line (args {:.2}), preds {:.2} B/line, defs {:.2} B/line",
        report.type_bytes_per_line(),
        report.arg_bytes_per_line(),
        report.preds_bytes_per_line(),
        report.def_index_bytes_per_line()
    );
    println!(
        "  files {:.2} B/line, strings {:.2} B/line",
        report.files_bytes_per_line(),
        report.strings_bytes_per_line()
    );
    println!(
        "  reserved {:.2} B/line; payload {:.2} B/line ({:.1} MB reserved, {:.1} MB held)",
        report.reserved_bytes_per_line(),
        ratio_of(report.payload_bytes as u64, report.lines),
        report.reserved_bytes as f64 / 1e6,
        report.payload_bytes as f64 / 1e6
    );
    println!(
        "  {:.0} bodies per MLOC, {:.1} stmts/body, {:.1} locals/body, {:.1} scopes/body",
        report.bodies_per_mloc(),
        report.stmts_per_body(),
        report.locals_per_body(),
        report.scopes_per_body()
    );
    match report.peak_rss_kb {
        Some(kb) => println!("  peak RSS {:.1} MB (this process)", kb as f64 / 1024.0),
        None => println!("  peak RSS unknown on this platform"),
    }
}
