//! A `#[cfg]` on a struct pattern's field decides whether that field is written.
//!
//! rustc evaluates `#[cfg]` on a pattern field the way it does on a struct literal's
//! initializer and on a match arm: the field is not there, not there-and-ignored. This
//! build read no attribute in a struct pattern at all, so both arms were kept — which
//! is `E0025` (the field bound twice) at best and a field matched against a value the
//! program never wrote at worst. `proc-macro2` writes one `Literal` field twice for
//! exactly this reason, `#[cfg(wrap_proc_macro)] inner: crate::imp::Literal::Fallback(…)`
//! beside `#[cfg(not(wrap_proc_macro))] inner: literal`, and it is what stopped
//! `src/fallback.rs:116`.
//!
//! The last test is the boundary: an attribute that is not a lint level is refused by
//! its own name rather than dropped, because rustc has no use for one there either.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// What one crate printed, and what building it said.
fn run(name: &str, source: &str) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("bustc-cfg-on-a-pattern-field-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    let binary = out.join("probe");
    let stdout = match binary.exists() {
        true => {
            let ran = Command::new(&binary).output().expect("the program runs");
            String::from_utf8_lossy(&ran.stdout).into_owned()
        }
        false => String::new(),
    };
    let _ = std::fs::remove_dir_all(&dir);
    (stdout, stderr)
}

/// The shape `proc-macro2`'s `fallback.rs` is written in: one field, two arms, one of
/// them gated. Keeping both is `E0025`, and keeping the gated one names a field the
/// struct does not have — so the tree that compiles here is the one that judged them.
#[test]
fn a_gated_pattern_field_is_dropped_and_the_live_one_kept() {
    let (stdout, stderr) = run(
        "both-arms",
        r#"
struct Literal {
    repr: String,
    negative: bool,
}

enum Imp {
    Fallback(Literal),
    Compiler,
}

fn describe(imp: Imp) -> String {
    match imp {
        Imp::Fallback(Literal {
            #[cfg(any())]
            negative: a_binding_no_host_can_reach,
            #[cfg(all())]
            repr: repr,
            negative,
        }) => {
            let _ = negative;
            repr
        }
        Imp::Compiler => "compiler".to_owned(),
    }
}

fn main() {
    let literal = Literal { repr: "negative".to_owned(), negative: true };
    println!("{} {}", describe(Imp::Fallback(literal)), "kept");
}
"#,
    );
    assert_eq!(stdout, "negative kept\n", "{stderr}");
    assert!(!stderr.contains("error"), "{stderr}");
}

/// The direction with no loud failure: the gated field is matched against a value the
/// program never writes, so a build that keeps it answers `no` — a plausible output
/// from a program that no longer means what it says.
#[test]
fn a_gated_pattern_field_is_not_matched_against() {
    let (stdout, stderr) = run(
        "quiet",
        r#"
struct Pair {
    a: u8,
    b: u8,
}

fn main() {
    let pair = Pair { a: 1, b: 0 };
    match pair {
        Pair {
            #[cfg(any())]
            a: 9u8,
            #[cfg(all())]
            b: 0u8,
            ..
        } => println!("matched"),
        _ => println!("no"),
    }
}
"#,
    );
    assert_eq!(stdout, "matched\n", "{stderr}");
    assert!(!stderr.contains("error"), "{stderr}");
}

/// A lint level is the one attribute family that changes nothing where it stands, so
/// it is carried and dropped rather than refused, and the field still binds.
#[test]
fn a_lint_level_on_a_pattern_field_is_inert() {
    let (stdout, stderr) = run(
        "lint-level",
        r#"
struct Pair {
    a: u8,
    b: u8,
}

fn main() {
    let pair = Pair { a: 5, b: 0 };
    match pair {
        Pair {
            #[allow(unused_variables)]
            a,
            ..
        } => println!("{}", a),
    }
}
"#,
    );
    assert_eq!(stdout, "5\n", "{stderr}");
    assert!(!stderr.contains("error"), "{stderr}");
}

/// The other rung of the same wall: `proc-macro2` writes the variant's whole path
/// (`crate::imp::Literal::Fallback(…)`), which is a pattern with more than two
/// segments. It resolves like any other qualified variant pattern.
#[test]
fn a_variant_pattern_may_be_written_with_the_whole_path() {
    let (stdout, stderr) = run(
        "qualified",
        r#"
mod syntax {
    pub mod expr {
        pub enum Kind {
            Call(u8),
            Leaf,
        }
    }
}

fn main() {
    let kind = syntax::expr::Kind::Call(12);
    match kind {
        syntax::expr::Kind::Call(n) => println!("call {}", n),
        syntax::expr::Kind::Leaf => println!("leaf"),
    }
}
"#,
    );
    assert_eq!(stdout, "call 12\n", "{stderr}");
    assert!(!stderr.contains("error"), "{stderr}");
}

/// And the qualifier still has to name the scrutinee's own enum: accepting more
/// segments than two must not turn into matching on the variant's name alone.
#[test]
fn a_qualified_variant_pattern_of_another_enum_is_a_mismatch() {
    let (stdout, stderr) = run(
        "other-enum",
        r#"
mod m {
    pub mod n {
        pub enum E1 {
            A(u8),
        }
        pub enum E2 {
            A(u8),
        }
    }
}

fn main() {
    let v = m::n::E1::A(1);
    match v {
        m::n::E2::A(x) => println!("{}", x),
    }
}
"#,
    );
    assert_eq!(stdout, "", "the program must not run");
    assert!(stderr.contains("E0308"), "{stderr}");
    assert!(stderr.contains("expected `E1`, found `E2`"), "{stderr}");
}

/// An attribute on a pattern field that is not a lint level is the refusal rustc
/// writes in its own words, not a field dropped as if the attribute were not there.
#[test]
fn an_attribute_that_is_not_a_lint_level_is_refused_by_name() {
    let (stdout, stderr) = run(
        "repr",
        r#"
struct Literal {
    repr: u32,
}

fn main() {
    let literal = Literal { repr: 1 };
    match literal {
        Literal { #[repr(C)] repr } => println!("{}", repr),
    }
}
"#,
    );
    assert_eq!(stdout, "", "the program must not run");
    assert!(stderr.contains("the attribute `repr(C)` on a pattern field"), "{stderr}");
}
