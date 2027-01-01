//! A field whose own type implements `Drop` leaves a parent that does not.
//!
//! rustc allows a field move out of any type that is not itself `Drop`: the
//! parent's destructor never runs over a hole, because it walks the fields the
//! move did not take and the taken field's glue belongs to its new owner. This
//! build refused the shape by name — `moving a field out of a struct` — because
//! its whole model of a partial move was "zero the slot and let the parent's
//! glue run", and zeros cannot make a `File`'s descriptor or a `Noisy`'s
//! destructor inert. It is the wall behind `BufReader::into_inner`, `TcpStream`,
//! `JoinHandle`, and any accessor that hands back an owned field.
//!
//! The release now walks the surviving fields and skips the moved one on the
//! paths that took it, so the shape compiles and every destructor runs exactly
//! once — which is what the expected output pins here: a build that copied the
//! field prints a `Noisy` twice, and one that dropped the copy as well frees a
//! buffer twice.
//!
//! The two refusals rustc keeps stay: `E0509` for a parent that implements
//! `Drop`, and `E0507` for a field behind a reference. Both are rustc's codes,
//! and neither may come back as this build's own `BUSTY002` sentence.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-drop-field-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Build one program with `compiler` and run it: `(stdout, stderr)`.
fn build_and_run(compiler: &Path, source: &str, name: &str) -> (String, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(compiler)
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "{} refused the program:\n{stderr}", compiler.display());
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        ran.status.success(),
        "the program exited {:?}:\n{}",
        ran.status.code(),
        String::from_utf8_lossy(&ran.stderr)
    );
    (String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

/// The stdout both compilers must produce from one program.
fn same_as_rustc(source: &str, name: &str) -> String {
    let (ours, _) = build_and_run(&bustc(), source, name);
    let (theirs, _) = build_and_run(Path::new("rustc"), source, name);
    assert_eq!(ours, theirs, "`{name}` printed differently than under rustc");
    ours
}

/// One program's refusal: our stderr, and rustc's, from the same source.
fn refuse_both_ways(source: &str, name: &str) -> (String, String) {
    let ours = refusal(&bustc(), source, name);
    let theirs = refusal(Path::new("rustc"), source, name);
    (ours, theirs)
}

fn refusal(compiler: &Path, source: &str, name: &str) -> String {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(compiler)
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!built.status.success(), "{} accepted a program rustc refuses", compiler.display());
    String::from_utf8_lossy(&built.stderr).into_owned()
}

const NOISY: &str = r#"
struct Noisy(&'static str);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}
"#;

/// The shape in the brief: a parent with a `Drop`-typed field, taken out by a
/// function that hands it on. The destructor prints exactly once, at the end of
/// the new owner's scope.
#[test]
fn a_drop_typed_field_leaves_a_parent_that_is_not_drop() {
    let source = format!(
        r#"{NOISY}
struct Holder {{
    value: Noisy,
    tag: u8,
}}

fn take(h: Holder) -> Noisy {{
    h.value
}}

fn main() {{
    let h = Holder {{ value: Noisy("moved"), tag: 1 }};
    let n = take(h);
    println!("{{}}", n.0);
}}
"#
    );
    let out = same_as_rustc(&source, "holder");
    assert_eq!(out, "moved\ndrop moved\n", "the field's destructor runs once, in its new owner's scope");
}

/// A partial move leaves the siblings readable and releaseable: the parent is not
/// usable whole again, but `h.tag` and `h.text` are still the parent's.
#[test]
fn a_partially_moved_parent_keeps_its_other_fields() {
    let source = format!(
        r#"{NOISY}
struct Holder {{
    value: Noisy,
    text: String,
    tag: u8,
}}

fn main() {{
    let h = Holder {{ value: Noisy("given away"), text: String::from("kept"), tag: 7 }};
    let n = h.value;
    println!("{{}} {{}} {{}}", h.text.len(), h.tag, n.0);
    println!("end");
}}
"#
    );
    let out = same_as_rustc(&source, "partial");
    // `h.text` is still the parent's, so the buffer is freed at the end of `main`
    // — after `end`, and after `n`'s destructor, in declaration order.
    assert_eq!(out, "4 7 given away\nend\ndrop given away\n");
}

/// The move is conditional: the flag that says "this path took the field" is a
/// runtime value, so the path that did not take it still releases the field. One
/// holder per path, both live in the same program, so a compile-time skip leaks
/// the kept one and a compile-time release frees the taken one twice.
#[test]
fn a_conditional_move_releases_the_field_on_the_other_path() {
    let source = format!(
        r#"{NOISY}
struct Holder {{
    value: Noisy,
    tag: u8,
}}

fn main() {{
    let n = vec![1u8, 2, 3].len();
    {{
        let h = Holder {{ value: Noisy("taken"), tag: 1 }};
        if n > 2 {{
            let given = h.value;
            println!("{{}}", given.0);
        }} else {{
            println!("{{}}", h.tag);
        }}
    }}
    {{
        let h = Holder {{ value: Noisy("kept"), tag: 2 }};
        if n > 5 {{
            let given = h.value;
            println!("{{}}", given.0);
        }} else {{
            println!("tag {{}}", h.tag);
        }}
    }}
    println!("end");
}}
"#
    );
    let out = same_as_rustc(&source, "conditional");
    // The taken field prints from its own scope; the kept one is released with
    // the parent at the end of the second block.
    assert_eq!(out, "taken\ndrop taken\ntag 2\ndrop kept\nend\n");
}

/// The accessor shape the wall blocked: a `self` taken by value hands its field
/// out, which is `BufReader::into_inner` and every type that has one.
#[test]
fn an_into_inner_by_body_hands_the_field_out() {
    let source = format!(
        r#"{NOISY}
struct Inner {{
    text: String,
}}

struct Wrapper<R> {{
    inner: R,
    buffer: Vec<u8>,
}}

impl<R> Wrapper<R> {{
    fn into_inner(self) -> R {{
        self.inner
    }}
}}

fn main() {{
    let w = Wrapper {{ inner: Inner {{ text: String::from("generic") }}, buffer: vec![0u8; 4] }};
    let inner = w.into_inner();
    println!("{{}}", inner.text);
}}
"#
    );
    let out = same_as_rustc(&source, "into-inner");
    assert_eq!(out, "generic\n");
}

/// A field of a temporary: the parent's remaining fields are released at the end
/// of the statement, and the moved field belongs to the new binding.
#[test]
fn a_drop_typed_field_leaves_a_temporary() {
    let source = format!(
        r#"{NOISY}
struct Temp {{
    value: Noisy,
    tail: Noisy,
}}

fn make() -> Temp {{
    Temp {{ value: Noisy("moved"), tail: Noisy("tail") }}
}}

fn main() {{
    let v = make().value;
    println!("{{}}", v.0);
    println!("end");
}}
"#
    );
    let out = same_as_rustc(&source, "temporary");
    assert_eq!(out, "drop tail\nmoved\nend\ndrop moved\n");
}

/// `E0509` stays: a parent that implements `Drop` has no field to give away,
/// because its destructor would run over the hole.
#[test]
fn a_drop_parent_still_refuses_with_e0509() {
    let source = format!(
        r#"{NOISY}
struct Parent {{
    value: Noisy,
}}

impl Drop for Parent {{
    fn drop(&mut self) {{
        println!("parent");
    }}
}}

fn take(p: Parent) -> Noisy {{
    p.value
}}

fn main() {{
    let p = Parent {{ value: Noisy("held") }};
    let n = take(p);
    println!("{{}}", n.0);
}}
"#
    );
    let (ours, theirs) = refuse_both_ways(&source, "e0509");
    assert!(theirs.contains("error[E0509]"), "rustc's answer is E0509:\n{theirs}");
    assert!(ours.contains("error[E0509]"), "the parent's `Drop` is rustc's own code:\n{ours}");
    assert!(
        !ours.contains("BUSTY002"),
        "this is rustc's refusal, not this build's unimplemented surface:\n{ours}"
    );
    assert!(
        !ours.contains("moving a field out of a struct"),
        "the narrowed sentence is not reachable from the shape it now answers:\n{ours}"
    );
}

/// `E0507` stays: a field behind a reference cannot leave the storage the borrow
/// promised to leave alone.
#[test]
fn a_field_behind_a_reference_still_refuses_with_e0507() {
    let source = format!(
        r#"{NOISY}
struct Holder {{
    value: Noisy,
}}

fn take(h: &Holder) -> Noisy {{
    h.value
}}

fn main() {{
    let h = Holder {{ value: Noisy("held") }};
    let n = take(&h);
    println!("{{}}", n.0);
}}
"#
    );
    let (ours, theirs) = refuse_both_ways(&source, "e0507");
    assert!(theirs.contains("error[E0507]"), "rustc's answer is E0507:\n{theirs}");
    assert!(ours.contains("error[E0507]"), "a move behind a reference is rustc's own code:\n{ours}");
    assert!(
        !ours.contains("BUSTY002"),
        "this is rustc's refusal, not this build's unimplemented surface:\n{ours}"
    );
}

/// A field of a temporary read through a **method's receiver** is a borrow, not a
/// move: nothing leaves the temporary, so the `Drop` question never arises and rustc
/// compiles it. This build refused it `E0509` — the code for the by-value move —
/// which was a wrong refusal on ordinary code.
#[test]
fn a_receiver_read_of_a_drop_parents_temporary_is_not_a_move() {
    let source = format!(
        r#"{NOISY}
struct Parent {{
    value: Noisy,
    tail: Vec<u8>,
}}

impl Drop for Parent {{
    fn drop(&mut self) {{
        println!("parent");
    }}
}}

fn make() -> Parent {{
    Parent {{ value: Noisy("held"), tail: vec![1u8, 2] }}
}}

fn main() {{
    println!("{{}}", make().tail.len());
    println!("end");
}}
"#
    );
    let out = same_as_rustc(&source, "receiver-borrow");
    assert_eq!(out, "2\nparent\ndrop held\nend\n");
}

/// `E0509` still answers the *by-value* use of the same field: the destructor would
/// run over the hole the move leaves. The temporary spelling refuses in rustc's own
/// code, exactly as the named-place spelling above does.
#[test]
fn a_drop_parent_still_refuses_a_temporary_field_move() {
    let source = format!(
        r#"{NOISY}
struct Parent {{
    value: Noisy,
}}

impl Drop for Parent {{
    fn drop(&mut self) {{
        println!("parent");
    }}
}}

fn make() -> Parent {{
    Parent {{ value: Noisy("held") }}
}}

fn main() {{
    let n = make().value;
    println!("{{}}", n.0);
}}
"#
    );
    let (ours, theirs) = refuse_both_ways(&source, "e0509-temporary");
    assert!(theirs.contains("error[E0509]"), "rustc's answer is E0509:\n{theirs}");
    assert!(ours.contains("error[E0509]"), "the parent's `Drop` is rustc's own code:\n{ours}");
    assert!(
        !ours.contains("BUSTY002"),
        "this is rustc's refusal, not this build's unimplemented surface:\n{ours}"
    );
    assert!(
        !ours.contains("which is behind a reference"),
        "the temporary spelling is not the reference one:\n{ours}"
    );
}

/// A field whose type is a generic wrapper is a move, not a copy: `Inner<T>` as
/// an open application was answered "owns nothing", so `let c = self.value`
/// copied the three words and the parent's release freed the buffer the copy
/// still owned. The shape is `RefCell::into_inner`'s body, which the proc-macro
/// host hit inside a `bustc`-built dylib.
#[test]
fn a_generic_wrapped_field_is_moved_not_copied() {
    let source = r#"
struct Inner<T> {
    value: T,
}

impl<T> Inner<T> {
    fn into_inner(self) -> T {
        self.value
    }
}

struct Wrap<T> {
    tag: u64,
    value: Inner<T>,
}

impl<T> Wrap<T> {
    fn into_inner(self) -> T {
        let cell = self.value;
        cell.into_inner()
    }
}

fn main() {
    let w = Wrap { tag: 7, value: Inner { value: vec![1u8, 2, 3] } };
    let v = w.into_inner();
    println!("{:?} {}", v, v.len());
}
"#;
    let out = same_as_rustc(source, "generic-wrapped-field-move");
    assert_eq!(out, "[1, 2, 3] 3\n");
}
