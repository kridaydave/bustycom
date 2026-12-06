//! `compat-census`: count the Rust surface of each file in a list, one JSON
//! object per file. The counting itself lives in `lib.rs`, where the fixture test
//! in `tests/known_counts.rs` pins it to constructs whose count is known.

use std::io::{BufRead, BufWriter, Write};
use std::process::ExitCode;

use compat_census::{parse, C};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut out_path: Option<String> = None;
    let mut list_path: Option<String> = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--out" => out_path = args.next(),
            "--files" => list_path = args.next(),
            other => {
                eprintln!("compat-census: unknown argument {other:?}; use [--files LIST] [--out OUT]");
                return ExitCode::from(2);
            }
        }
    }
    let stdin = std::io::stdin();
    let reader: Box<dyn BufRead> = match &list_path {
        Some(p) => match std::fs::File::open(p) {
            Ok(f) => Box::new(std::io::BufReader::new(f)),
            Err(e) => {
                eprintln!("compat-census: {p}: {e}");
                return ExitCode::from(2);
            }
        },
        None => Box::new(stdin.lock()),
    };
    let sink: Box<dyn Write> = match &out_path {
        Some(p) => match std::fs::File::create(p) {
            Ok(f) => Box::new(BufWriter::new(f)),
            Err(e) => {
                eprintln!("compat-census: {p}: {e}");
                return ExitCode::from(2);
            }
        },
        None => Box::new(BufWriter::new(std::io::stdout())),
    };
    let mut sink = sink;
    let mut read = 0u64;
    let mut failed = 0u64;
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                eprintln!("compat-census: reading the file list: {e}");
                return ExitCode::from(2);
            }
        };
        let path = line.trim();
        if path.is_empty() {
            continue;
        }
        read += 1;
        let src = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                failed += 1;
                let row = C::default().json(path, 0, false, &Some(format!("read: {e}")));
                writeln!(sink, "{row}").ok();
                continue;
            }
        };
        let lines = src.lines().count() as u64;
        match parse(&src) {
            Ok(c) => {
                let row = c.json(path, lines, true, &None);
                writeln!(sink, "{row}").ok();
            }
            Err(e) => {
                failed += 1;
                let row = C::default().json(path, lines, false, &Some(format!("parse: {e}")));
                writeln!(sink, "{row}").ok();
            }
        }
    }
    if let Err(e) = sink.flush() {
        eprintln!("compat-census: writing output: {e}");
        return ExitCode::from(2);
    }
    eprintln!("compat-census: {read} files read, {failed} unparsed");
    if read == 0 {
        eprintln!("compat-census: the file list was empty, so nothing was counted");
        return ExitCode::from(2);
    }
    ExitCode::SUCCESS
}
