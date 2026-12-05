//! Driver. `paired` interleaves the three variants inside one process; `single`
//! runs one cell for the peak-RSS measurement, which needs a fresh process.

use std::hint::black_box;
use std::time::Instant;

use generics_cost::codec::{self, Encode};
use generics_cost::{collect, Rec};

struct Args {
    variants: Vec<&'static str>,
    shape: String,
    payload: String,
    phase: String,
    variant: Option<String>,
    kind: usize,
    n: usize,
    reps: usize,
    rounds: usize,
    inner: usize,
}

fn parse_args() -> (String, Args) {
    let mut cmd = String::from("paired");
    let mut a = Args {
        variants: vec!["mono", "dyn", "dict"],
        shape: "A".into(),
        payload: "mix".into(),
        phase: "full".into(),
        variant: None,
        kind: 0,
        n: 1_000_000,
        reps: 5,
        rounds: 15,
        inner: 3,
    };
    let mut it = std::env::args().skip(1);
    if let Some(c) = it.next() {
        cmd = c;
    }
    while let Some(k) = it.next() {
        let v = it.next().unwrap_or_default();
        match k.as_str() {
            "--shape" => a.shape = v,
            "--variant" => a.variant = Some(v),
            "--phase" => a.phase = v,
            "--payload" => a.payload = v,
            "--kind" => a.kind = v.parse().unwrap_or(0),
            "--n" => a.n = v.parse().unwrap_or(1_000_000),
            "--reps" => a.reps = v.parse().unwrap_or(5),
            "--rounds" => a.rounds = v.parse().unwrap_or(15),
            "--inner" => a.inner = v.parse().unwrap_or(3),
            "--variants" => {
                let leaked: &'static str = Box::leak(v.into_boxed_str());
                a.variants = leaked.split(',').collect();
            }
            other => panic!("unknown flag {other}"),
        }
    }
    (cmd, a)
}

fn peak_rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmHWM:"))
                .and_then(|l| l.split_whitespace().nth(1).and_then(|v| v.parse().ok()))
        })
        .unwrap_or(0)
}

fn v_of(s: &str) -> collect::Variant {
    match s {
        "mono" => collect::Variant::Mono,
        "dyn" => collect::Variant::Dyn,
        "dict" => collect::Variant::Dict,
        "noinline" => collect::Variant::NoInline,
        other => panic!("unknown variant {other}"),
    }
}

fn cv_of(s: &str) -> codec::Variant {
    match s {
        "mono" => codec::Variant::Mono,
        "dyn" => codec::Variant::Dyn,
        "dict" => codec::Variant::Dict,
        other => panic!("unknown variant {other}"),
    }
}

/// One timed call of one cell. `scratch` is the prebuilt input for shape A `proc`
/// and the output buffer for shape B; both are allocated before the clock starts.
#[inline(never)]
fn call(
    shape: &str,
    phase: &str,
    variant: &str,
    kind: usize,
    n: usize,
    input: &[Rec],
    prepared: &codec::Prepared,
    mixed: &[&dyn Encode],
    out: &mut String,
    sink: &mut u64,
) -> u64 {
    let t = Instant::now();
    let r = match shape {
        "A" if phase == "full" => collect::full(v_of(variant), kind, n),
        "A" => collect::proc(v_of(variant), kind, input),
        "B" => codec::encode(cv_of(variant), prepared, mixed, out),
        other => panic!("unknown shape/phase {other}/{phase}"),
    };
    *sink = sink.wrapping_add(black_box(r));
    t.elapsed().as_nanos() as u64
}

fn main() {
    let (cmd, a) = parse_args();
    let mut out = String::with_capacity(1 << 24);
    let mut sink = 0u64;
    let kinds: &[usize] = if a.shape == "A" { &[0, 1, 2, 3] } else { &[0] };

    // Setup, outside every timed region.
    let input = if a.shape == "A" {
        collect::build(a.n, 0xA5A5_5A5A)
    } else {
        Vec::new()
    };
    let prepared = match (a.shape.as_str(), a.payload.as_str()) {
        ("B", "thin") => codec::prepare_thin(a.n),
        ("B", _) => codec::prepare(a.n / 4),
        _ => codec::prepare(1),
    };
    let mixed = prepared.mixed();

    match cmd.as_str() {
        "single" => {
            let variant = a.variant.clone().unwrap_or_else(|| "mono".into());
            call(
                &a.shape, &a.phase, &variant, a.kind, a.n, &input, &prepared, &mixed, &mut out,
                &mut sink,
            );
            let mut times = Vec::with_capacity(a.reps);
            for _ in 0..a.reps {
                times.push(call(
                    &a.shape, &a.phase, &variant, a.kind, a.n, &input, &prepared, &mixed, &mut out,
                    &mut sink,
                ));
            }
            let mut sorted = times.clone();
            sorted.sort_unstable();
            let digest = if a.shape == "B" { codec::digest(&out) } else { 0 };
            println!(
                "{{\"shape\":\"{}\",\"phase\":\"{}\",\"payload\":\"{}\",\"variant\":\"{}\",\"kind\":{},\"n\":{},\"times_ns\":{:?},\"median_ns\":{},\"min_ns\":{},\"vmhwm_kb\":{},\"sink\":{},\"digest\":{}}}",
                a.shape,
                a.phase,
                a.payload,
                variant,
                a.kind,
                a.n,
                times,
                sorted[sorted.len() / 2],
                sorted[0],
                peak_rss_kb(),
                sink,
                digest
            );
        }
        "paired" => {
            // Interleaved rounds: every variant runs in every round and the order
            // flips each round, so drift (thermal, other load on the host) is common
            // to all three and the per-round ratio is the drift-free quantity.
            let names: Vec<&str> = a.variants.clone();
            for &name in names.iter() {
                for &k in kinds {
                    call(
                        &a.shape, &a.phase, name, k, a.n, &input, &prepared, &mixed, &mut out,
                        &mut sink,
                    );
                }
            }
            let mut rows = Vec::new();
            for round in 0..a.rounds {
                for &k in kinds {
                    let mut order = names.clone();
                    if round % 2 != 0 {
                        order.reverse();
                    }
                    for &name in order.iter() {
                        // `inner` back-to-back calls per variant per round, recorded as
                        // their minimum: the least-interfered run of the three, which
                        // is the robust estimator when the host preempts us.
                        let mut ns = u64::MAX;
                        for _ in 0..a.inner.max(1) {
                            ns = ns.min(call(
                                &a.shape, &a.phase, name, k, a.n, &input, &prepared, &mixed,
                                &mut out, &mut sink,
                            ));
                        }
                        rows.push(format!(
                            "{{\"round\":{},\"kind\":{},\"variant\":\"{}\",\"ns\":{}}}",
                            round, k, name, ns
                        ));
                    }
                }
            }
            let digest = if a.shape == "B" { codec::digest(&out) } else { 0 };
            println!(
                "{{\"shape\":\"{}\",\"phase\":\"{}\",\"payload\":\"{}\",\"n\":{},\"rounds\":{},\"items\":{},\"out_bytes\":{},\"vmhwm_kb\":{},\"sink\":{},\"digest\":{},\"rows\":[{}]}}",
                a.shape,
                a.phase,
                a.payload,
                a.n,
                a.rounds,
                prepared.count,
                out.len(),
                peak_rss_kb(),
                sink,
                digest,
                rows.join(",")
            );
        }
        other => panic!("unknown subcommand {other}"),
    }
    let _ = <codec::N1 as Encode>::encode;
}
