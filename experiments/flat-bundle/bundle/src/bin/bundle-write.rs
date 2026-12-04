//! `bundle-write` — generate the source and lower it into one slice dump.
//!
//! The step is deliberately outside the two measured arms: it is the work a
//! frontend does once, and both arms spend its output. Its own peak is reported
//! so the dump is not a free lunch nobody paid for.
//!
//! One JSON object on stdout; the exit code is 2 on bad input.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use bundle::source::{generate, SourceShape};
use bundle::write::write_bundle;

const USAGE: &str = "usage: bundle-write --source <file.rs> [--bundle <file.bundle>] \
                     --items N --stmts N [--seed N]";

struct Args {
    source: PathBuf,
    bundle: Option<PathBuf>,
    shape: SourceShape,
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(why) => {
            println!("{}", json_error(&why));
            return ExitCode::from(2);
        }
    };
    if let Err(why) = run(&args) {
        println!("{}", json_error(&why));
        return ExitCode::from(2);
    }
    ExitCode::SUCCESS
}

fn parse_args() -> Result<Args, String> {
    let mut source = None;
    let mut bundle = None;
    let mut items = 0usize;
    let mut stmts = 0usize;
    let mut seed = 20_261_204u64;
    let mut argv = std::env::args().skip(1);
    while let Some(flag) = argv.next() {
        let mut value = || argv.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--source" => source = Some(PathBuf::from(value()?)),
            "--bundle" => bundle = Some(PathBuf::from(value()?)),
            "--items" => items = number(&value()?, "--items")?,
            "--stmts" => stmts = number(&value()?, "--stmts")?,
            "--seed" => seed = number(&value()?, "--seed")? as u64,
            "--help" | "-h" => return Err(USAGE.to_string()),
            other => return Err(format!("unknown flag {other:?}\n{USAGE}")),
        }
    }
    let source = source.ok_or_else(|| format!("--source is required\n{USAGE}"))?;
    if items == 0 || stmts == 0 {
        return Err(format!("--items and --stmts must be positive\n{USAGE}"));
    }
    Ok(Args {
        source,
        bundle,
        shape: SourceShape::new(items, stmts, seed),
    })
}

fn number(text: &str, flag: &str) -> Result<usize, String> {
    text.parse()
        .map_err(|_| format!("{flag} needs a positive integer, got {text:?}"))
}

fn run(args: &Args) -> Result<(), String> {
    let text = generate(&args.shape);
    fs::write(&args.source, &text).map_err(|why| format!("{:?}: {why}", args.source))?;
    let mut line = format!(
        "{{\"items\":{},\"stmts\":{},\"seed\":{},\"source_path\":\"{}\",\
         \"source_bytes\":{},\"source_lines\":{}",
        args.shape.items,
        args.shape.stmts,
        args.shape.seed,
        args.source.display(),
        text.len(),
        text.lines().count()
    );
    if let Some(path) = &args.bundle {
        let summary = write_bundle(&text, path).map_err(|why| format!("{path:?}: {why}"))?;
        line.push_str(&format!(
            ",\"bundle_path\":\"{}\",\"bundle_bytes\":{},\"index_bytes\":{},\
             \"block_bytes\":{},\"file_bytes\":{},\"in_memory_bytes\":{},\
             \"bundle_stmts\":{}",
            path.display(),
            summary.bundle_bytes,
            summary.index_bytes,
            summary.block_bytes,
            summary.file_bytes,
            summary.in_memory_bytes,
            summary.stmts
        ));
    }
    line.push('}');
    println!("{line}");
    Ok(())
}

fn json_error(why: &str) -> String {
    let mut escaped = String::with_capacity(why.len() + 2);
    for ch in why.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            ch => escaped.push(ch),
        }
    }
    format!("{{\"error\":\"{escaped}\"}}")
}
