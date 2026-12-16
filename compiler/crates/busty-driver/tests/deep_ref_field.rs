//! A field read through two reference layers, in a body that holds no value of the
//! struct itself.
//!
//! `fn show(q: &&P) { println!("{}", (*q).y); }` printed `P`'s **first** field where
//! rustc prints the one named: every index addressed member zero, silently, on the
//! native backend, and the same program was a `BUSTY001` under `BUSTY_BACKEND=llvm`
//! because the module emitted a `getelementptr` into a `%adt` it never declared —
//! `base element of getelementptr must be sized`.
//!
//! The cause is the module's type walk, not the place: `&&P` is a `Ty::RefTo` whose
//! pointee is the `&P`, and `adt_defs` followed a `Ptr` and a `Box` to their pointee
//! but not a reference row's. A body that only ever sees `P` through two `&`s — a
//! two-layer callee, a heartbeat away from the pattern `find`/`filter` predicates
//! write — therefore declared no `%adt` for it, and the native encoder's
//! `field_offset` answers zero for a name it does not hold. `main` read the right
//! field only because it also builds a `P` of its own.
//!
//! So these tests compile and run programs with a *callee* as the only reader, and
//! assert the numbers rustc prints. The first reads three fields through two layers,
//! where a member-zero bug prints the first three times rather than nothing.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// A scratch directory named for the test that owns it: two tests in one process
/// share a pid, so a directory named from the pid alone is shared mutable state.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-deep-ref-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Compile `source` as a program and run it, answering its stdout. `backend` is the
/// value `BUSTY_BACKEND` carries, or `None` for whatever the build defaults to.
fn run(source: &str, name: &str, backend: Option<&str>) -> (String, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let mut build = Command::new(bustc());
    build.args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"]).arg("--out-dir").arg(&out).arg(&file);
    if let Some(backend) = backend {
        build.env("BUSTY_BACKEND", backend);
    }
    let built = build.output().expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "{name}: this build refused a program rustc runs:\n{stderr}");
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    (stderr, stdout)
}

/// Three fields read through two layers in a callee, then written, matched, looped
/// over, called through, built into a struct and a tuple, and read in a closure.
const POSITIONS: &str = r#"
struct P { a: i64, y: i64, z: i64 }
struct W { v: i64 }

fn take(n: i64) -> i64 { n * 10 }

fn all(q: &&P) { println!("all {} {} {}", (*q).a, (*q).y, (*q).z); }
fn one(q: &P) { println!("one {}", q.y); }
fn copied(q: &&P) -> i64 { let w = *q; println!("copied {}", (*w).y); (*w).y }
fn ret(q: &&P) -> i64 { (*q).y }
fn arg(q: &&P) -> i64 { take((*q).y) }
fn matched(q: &&P) -> i64 { match (*q).y { 2 => 20, _ => 0 } }
fn looped(q: &&P) -> i64 {
    let mut sum = 0;
    for _ in 0..3 { sum = sum + (*q).z; }
    sum
}
fn while_loop(q: &&P) -> i64 {
    let mut n = 0;
    let mut i = 0;
    while i < 2 { n = n + (*q).y; i = i + 1; }
    n
}
fn closure(q: &&P) -> i64 { let f = || (*q).y; f() + f() }
fn built(q: &&P) -> i64 { let w = W { v: (*q).y }; w.v }
fn tupled(q: &&P) -> i64 { let t = ((*q).y, 9); t.0 }

struct Q { p: P, w: i64 }
fn nested(q: &&Q) { println!("nested {} {}", (*q).p.y, (*q).p.z); }

impl P { fn third(&self) -> i64 { self.z } }
fn method(q: &&P) -> i64 { (*q).third() }

fn main() {
    let p = P { a: 1, y: 2, z: 3 };
    let pref = &p;
    let two = &pref;
    all(two);
    one(&p);
    copied(two);
    println!("ret {}", ret(two));
    println!("arg {}", arg(two));
    println!("matched {}", matched(two));
    println!("looped {}", looped(two));
    println!("while {}", while_loop(two));
    println!("closure {}", closure(two));
    println!("built {}", built(two));
    println!("tupled {}", tupled(two));
    let q = Q { p: P { a: 4, y: 7, z: 8 }, w: 9 };
    let qref = &q;
    nested(&qref);
    println!("method {}", method(two));
    let v = vec![P { a: 5, y: 7, z: 1 }, P { a: 6, y: 9, z: 0 }];
    match v.iter().find(|e| (*e).y == 7) { Some(e) => println!("find {}", (*e).z), None => println!("find none") }
}
"#;

const POSITIONS_EXPECTED: &str = "all 1 2 3\none 2\ncopied 2\nret 2\narg 20\nmatched 20\nlooped 9\nwhile 4\nclosure 4\nbuilt 2\ntupled 2\nnested 7 8\nmethod 3\nfind 1\n";

#[test]
fn a_callee_reads_every_field_through_two_reference_layers() {
    let (_, stdout) = run(POSITIONS, "positions", None);
    assert_eq!(stdout, POSITIONS_EXPECTED, "the native backend read the wrong member of a two-layer place");
}

/// The same program under the text backend: the arm that refused it outright rather
/// than printing the wrong number, because the module named a `%adt` it never
/// declared.
#[test]
fn the_llvm_backend_reads_every_field_through_two_reference_layers() {
    let (stderr, stdout) = run(POSITIONS, "positions-llvm", Some("llvm"));
    if stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature") {
        eprintln!("no LLVM assembler on this host, so the text arm was not exercised:\n{stderr}");
        return;
    }
    assert_eq!(stdout, POSITIONS_EXPECTED, "the LLVM backend read the wrong member of a two-layer place");
}

/// The seam: a build that mapped anything but `llvm` to the native encoder would
/// leave the test above compiling a program the text arm never saw.
#[test]
fn the_llvm_backend_is_the_one_this_test_selects() {
    let printed = Command::new(bustc()).args(["--print", "busty-backend"]).env("BUSTY_BACKEND", "llvm").output();
    let Ok(printed) = printed else { return };
    let backend = String::from_utf8_lossy(&printed.stdout).trim().to_owned();
    assert!(backend.starts_with("llvm"), "`BUSTY_BACKEND=llvm` selected `{backend}`, so the test above would not exercise the LLVM arm");
}

/// `&&P` is a `Ty::RefTo` whose pointee is a `Ty::Ref`; the pointee of a reference
/// row is a type the module names, so a two-layer place in a body that holds no `P`
/// at all must still compute `P`'s member. Pinned separately from the sweep above
/// because this is the shape that regressed silently: one field, one number.
#[test]
fn a_two_layer_callee_that_owns_no_value_of_the_struct() {
    let source = r#"
struct P { a: i64, y: i64 }
fn show(q: &&P) { println!("{}", (*q).y); }
fn main() {
    let p = P { a: 1, y: 2 };
    let pref = &p;
    show(&pref);
}
"#;
    let (_, stdout) = run(source, "owned-none", None);
    assert_eq!(stdout, "2\n");
}
