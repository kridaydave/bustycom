//! `flat-bundle` — one measured arm of M5.
//!
//! Three arms, each a whole process whose `ru_maxrss` is the number the sweep
//! reads:
//!
//! - `frontend`: parse and lower every item into one global store, then stop.
//!   Its peak is `X`, the frontend the codegen phase inherits.
//! - `build`: the same, then optimise every body with `W` workers holding their
//!   machine graphs at once. This is rustc's shape: all IR resident, codegen on
//!   top of it.
//! - `stream`: hold the bundle's index once and feed `W` workers one item at a
//!   time, each materialising and dropping it. This is the shape being priced.
//!
//! One JSON object on stdout; the exit code is 2 on bad input and 0 otherwise.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Barrier;
use std::thread;

use bundle::parse::parse_source;
use worker::backend::{Backend, Irs};
use worker::read::Bundle;
use worker::store::{ItemView, Store};

const USAGE: &str = "usage: flat-bundle --arm frontend|build|stream \
                     (--source <file.rs> | --bundle <file.bundle>) [--workers N]";

struct Args {
    arm: String,
    source: Option<PathBuf>,
    bundle: Option<PathBuf>,
    workers: usize,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        arm: String::new(),
        source: None,
        bundle: None,
        workers: 1,
    };
    let mut argv = std::env::args().skip(1);
    while let Some(flag) = argv.next() {
        let mut value = || argv.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--arm" => args.arm = value()?,
            "--source" => args.source = Some(PathBuf::from(value()?)),
            "--bundle" => args.bundle = Some(PathBuf::from(value()?)),
            "--workers" => {
                args.workers = value()?
                    .parse()
                    .map_err(|_| "--workers needs a positive integer".to_string())?
            }
            "--help" | "-h" => return Err(USAGE.to_string()),
            other => return Err(format!("unknown flag {other:?}\n{USAGE}")),
        }
    }
    if args.workers == 0 {
        return Err("--workers must be at least 1".to_string());
    }
    if !matches!(args.arm.as_str(), "frontend" | "build" | "stream") {
        return Err(format!("--arm must be frontend, build or stream\n{USAGE}"));
    }
    if args.arm == "stream" && args.bundle.is_none() {
        return Err("--arm stream needs --bundle".to_string());
    }
    if args.arm != "stream" && args.source.is_none() {
        return Err("--arm frontend and build need --source".to_string());
    }
    Ok(args)
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(why) => {
            println!("{}", json_error(&why));
            return ExitCode::from(2);
        }
    };
    match run(&args) {
        Ok(line) => {
            println!("{line}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            println!("{}", json_error(&why));
            ExitCode::from(2)
        }
    }
}

fn run(args: &Args) -> Result<String, String> {
    match args.arm.as_str() {
        "frontend" => arm_frontend(args),
        "build" => arm_build(args),
        "stream" => arm_stream(args),
        _ => unreachable!(),
    }
}

/// Parse and lower every item into one store. Peak RSS of this process is `X`.
fn arm_frontend(args: &Args) -> Result<String, String> {
    let path = args.source.clone().expect("checked");
    let text = fs::read_to_string(&path).map_err(|why| format!("{path:?}: {why}"))?;
    let mut store = Store::new();
    let items = lower_all(&text, &mut store)?;
    let store_bytes = store.resident_bytes();
    let rows = row_counts(&store);
    // Hold the store to the end: `X` is what the process was carrying when it
    // stopped, not what it freed before printing.
    let _held = std::hint::black_box(&store);
    // Accounted bytes: every number the instrument can name. What the process
    // holds above this is the GAP the 10 ms sampler reports, not a pass row.
    let accounted = text.len() + store_bytes;
    Ok(format!(
        "{{\"arm\":\"frontend\",\"items\":{items},\"workers\":1,\
         \"source_bytes\":{},\"store_bytes\":{store_bytes},{rows},\
         \"accounted_bytes\":{accounted}}}",
        text.len()
    ))
}

/// Lower everything, then optimise every body with `W` workers.
fn arm_build(args: &Args) -> Result<String, String> {
    let path = args.source.clone().expect("checked");
    let text = fs::read_to_string(&path).map_err(|why| format!("{path:?}: {why}"))?;
    let mut store = Store::new();
    let items = lower_all(&text, &mut store)?;
    let store_bytes = store.resident_bytes();
    let rows = row_counts(&store);
    let (hash, artifact_bytes, working_set) = optimise_parallel(&store, args.workers);
    let accounted = text.len() + store_bytes + working_set + artifact_bytes;
    let _held = std::hint::black_box(&store);
    Ok(format!(
        "{{\"arm\":\"build\",\"items\":{items},\"workers\":{},\
         \"source_bytes\":{},\"store_bytes\":{store_bytes},{rows},\
         \"working_set_bytes\":{working_set},\"artifact_bytes\":{artifact_bytes},\
         \"artifact_hash\":{hash},\"accounted_bytes\":{accounted}}}",
        args.workers,
        text.len()
    ))
}

/// Feed `W` workers one item at a time out of the bundle.
fn arm_stream(args: &Args) -> Result<String, String> {
    let path = args.bundle.clone().expect("checked");
    let bundle = Bundle::open(&path).map_err(|why| format!("{path:?}: {why}"))?;
    if bundle.items() == 0 {
        return Err("bundle holds no items".to_string());
    }
    let workers = args.workers.min(bundle.items()).max(1);
    let barrier = Barrier::new(workers);
    let (hash, artifact_bytes, working_set, stmts) = thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers);
        for worker in 0..workers {
            let barrier = &barrier;
            let bundle = &bundle;
            handles.push(scope.spawn(move || {
                let mut backend = Backend::new();
                let mut buffer: Vec<u8> = Vec::new();
                let mut hash = 0u64;
                let mut artifact = 0usize;
                let mut stmts = 0usize;
                for index in (worker..bundle.items()).step_by(workers) {
                    // One block in, one item out, the block dropped before the
                    // next one is read.
                    if bundle.read_block(index, &mut buffer).is_err() {
                        continue;
                    }
                    let block = match bundle::format::ItemBlock::decode(&buffer) {
                        Ok(block) => block,
                        Err(_) => continue,
                    };
                    let view = ItemView(&block);
                    for body in view.bodies() {
                        let outcome = backend.run(&view, body, &mut hash);
                        artifact += outcome.artifact_bytes;
                        stmts += outcome.ops;
                    }
                }
                barrier.wait();
                (hash, artifact, backend.working_set_bytes(), stmts)
            }));
        }
        handles
            .into_iter()
            .map(|handle| handle.join().expect("worker panicked"))
            .fold(
                (0u64, 0usize, 0usize, 0usize),
                |(h1, a1, w1, s1), (h2, a2, w2, s2)| {
                    (h1.wrapping_add(h2), a1 + a2, w1.max(w2), s1 + s2)
                },
            )
    });
    let accounted = bundle.index_bytes + bundle.file_bytes + bundle.blocks_bytes() + working_set + artifact_bytes;
    Ok(format!(
        "{{\"arm\":\"stream\",\"items\":{},\"workers\":{workers},\
         \"bundle_bytes\":{},\"index_bytes\":{},\"file_bytes\":{},\
         \"stmts\":{stmts},\"working_set_bytes\":{working_set},\
         \"artifact_bytes\":{artifact_bytes},\"artifact_hash\":{hash},\
         \"accounted_bytes\":{accounted}}}",
        bundle.items(),
        fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0),
        bundle.index_bytes,
        bundle.file_bytes,
    ))
}

/// Lower every item into the store, dropping each item's temporary IR as it goes.
fn lower_all(text: &str, store: &mut Store) -> Result<usize, String> {
    let parsed = parse_source(text)?;
    let items = parsed.len();
    for item in &parsed {
        let ir = bundle::lower_item(item, 0);
        store.append(&ir);
    }
    Ok(items)
}

fn optimise_parallel<S: Irs + Sync>(store: &S, workers: usize) -> (u64, usize, usize) {
    let bodies = store.bodies();
    let workers = workers.min(bodies.len()).max(1);
    let barrier = Barrier::new(workers);
    thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers);
        for worker in 0..workers {
            let barrier = &barrier;
            handles.push(scope.spawn(move || {
                let mut backend = Backend::new();
                let mut hash = 0u64;
                let mut artifact = 0usize;
                for body in bodies.iter().skip(worker).step_by(workers) {
                    let outcome = backend.run(store, body, &mut hash);
                    artifact += outcome.artifact_bytes;
                }
                // Hold every worker's graph until all of them have finished, so
                // the peak is `W` working sets and not whichever overlap the
                // scheduler happened to give us.
                barrier.wait();
                (hash, artifact, backend.working_set_bytes())
            }));
        }
        handles
            .into_iter()
            .map(|handle| handle.join().expect("worker panicked"))
            .fold(
                (0u64, 0usize, 0usize),
                |(h1, a1, w1), (h2, a2, w2)| (h1.wrapping_add(h2), a1 + a2, w1 + w2),
            )
    })
}

fn row_counts(store: &Store) -> String {
    format!(
        "\"types\":{},\"stmts\":{},\"locals\":{},\"hir\":{},\"bodies\":{},\"strings\":{},\
         \"interner_bytes\":{}",
        store.types.len(),
        store.stmt_rows.len(),
        store.locals.len(),
        store.hir.len(),
        store.bodies.len(),
        store.string_rows.len(),
        store.interner_bytes()
    )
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
