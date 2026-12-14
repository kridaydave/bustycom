//! What an `impl` owes a trait whose declaration this build could not read whole.
//!
//! A crate-declared trait gets its row before its members are read, and the member
//! list is written last, so a declaration that stops part way keeps a row with no
//! methods at all. The member check (`E0407`) asks that row what the trait names,
//! and a list that was never read answers "nothing": every method the impl wrote
//! then reads as a name the trait never promised. `serde_core` pays for this five
//! times over — `Serializer` (31 impl methods), `IntoDeserializer` (44), `MapAccess`
//! (7), `EnumAccess` (5), `SeqAccess` (3) — for 90 errors over two walls.
//!
//! The declaration has already reported what stopped it, once, at the member that
//! stopped it. These tests pin that the impls report nothing on top of it, and that
//! a declaration this build *did* read still answers `E0407` for a name it never
//! wrote — the check is not skipped for every trait, only for the one that was cut
//! short.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// The program was refused, and this is what the compiler said.
fn refuse(source: &str, name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("bustc-trait-member-{}-{name}", std::process::id()));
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
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!built.status.success(), "{name}: a program this build refuses compiled");
    String::from_utf8_lossy(&built.stderr).into_owned()
}

/// Every diagnostic code the run printed, in order.
fn codes(stderr: &str) -> Vec<String> {
    stderr
        .lines()
        .filter(|line| line.starts_with("error["))
        .map(|line| line[..=line.find(']').unwrap_or(line.len() - 1)].to_owned())
        .collect()
}

/// The bound on an associated type that names arguments stops the declaration
/// before its methods are read, and the impl that follows names a method the
/// declaration does write.
#[test]
fn an_unread_bound_on_an_associated_type_refuses_once() {
    let stderr = refuse(
        r#"
trait Carrier<K> {
    type Item;
}

trait Broken {
    type Out: Carrier<u8>;
    fn make(&self) -> u8;
}

struct S;

impl Broken for S {
    type Out = ();
    fn make(&self) -> u8 {
        1
    }
}

fn main() {
    println!("{}", S.make());
}
"#,
        "applied-bound",
    );
    assert_eq!(
        codes(&stderr),
        vec!["error[BUSTY002]"],
        "the declaration's one refusal is the whole list: {stderr}"
    );
    assert!(
        stderr.contains("a bound on an associated type that names type arguments"),
        "the refused bound is named: {stderr}"
    );
}

/// An `Option` whose payload this build cannot lay out stops the declaration at
/// the method that writes it, after one method has already been read.
///
/// The payload is an array of a parameter — `Option<T>` itself is a shape this
/// build now lays out (the tag beside a parameter's slot, substituted at the
/// instantiation), so it no longer stops anything. The claim is the same: the
/// member list is written up to the member that stopped it, the impl's own method
/// is refused too because it writes the same type, and neither is an `E0407`.
#[test]
fn an_unread_method_stops_the_declaration_at_that_method() {
    let stderr = refuse(
        r#"
trait Seq {
    fn next<T>(&mut self) -> Option<[T; 3]>;
    fn len(&self) -> u64;
}

struct S {
    n: u64,
}

impl Seq for S {
    fn next<T>(&mut self) -> Option<[T; 3]> {
        None
    }
    fn len(&self) -> u64 {
        self.n
    }
}

fn main() {
    let mut s = S { n: 3 };
    println!("{}", s.len());
}
"#,
        "option-parameter",
    );
    assert_eq!(
        codes(&stderr),
        vec!["error[BUSTY002]", "error[BUSTY002]"],
        "the declaration's method and the impl's own method are each refused by name, and no \
         `E0407` stands over either: {stderr}"
    );
}

/// The check still fires for a declaration this build read whole: a method the
/// trait never wrote is `E0407`, and the ones it did write are not.
#[test]
fn a_read_declaration_still_refuses_a_member_it_never_wrote() {
    let stderr = refuse(
        r#"
trait T {
    fn a(&self) -> i64;
}

struct S {
    n: i64,
}

impl T for S {
    fn a(&self) -> i64 {
        self.n
    }

    fn b(&self) -> i64 {
        self.n + 1
    }
}

fn main() {
    println!("{}", S { n: 1 }.a());
}
"#,
        "declared-member",
    );
    assert_eq!(codes(&stderr), vec!["error[E0407]"], "exactly the one name the trait never wrote: {stderr}");
    assert!(stderr.contains("method `b` is not a member of trait `T`"), "{stderr}");
}
