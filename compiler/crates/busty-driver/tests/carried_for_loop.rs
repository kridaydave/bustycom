//! A carried body that walks a `for` loop over a **type parameter** crosses: the
//! loop is `IntoIterator::into_iter` and `Iterator::next` over the declared bound,
//! and the dependent instantiates it at the concrete iterator the caller passes.
//!
//! `proc_macro2`'s `wrapper::TokenStream::extend` is the instance: its body walks
//! `for token in tokens` where `tokens: I` and `I: IntoIterator<Item = TokenTree>`.
//!
//! Every case is a program: the dependent compiles against a dependency built the
//! way cargo builds one, runs, and is compared with the toolchain's rustc on its
//! bytes.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("bustc-for-carry-{}-{name}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn run(args: &[&std::ffi::OsStr]) -> (Option<i32>, String, String) {
    let output = Command::new(bustc()).args(args).output().expect("bustc runs");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// A generic function that sums a walk over its own parameter's `IntoIterator`
/// bound, and a second one that returns the iterator it built.
const DEP: &str = "\
pub struct Counter {
    pub at: u64,
    pub end: u64,
}

impl Iterator for Counter {
    type Item = u64;
    fn next(&mut self) -> Option<u64> {
        if self.at >= self.end {
            None
        } else {
            let value = self.at;
            self.at = self.at + 1;
            Some(value)
        }
    }
}

pub fn total<I: IntoIterator<Item = u64>>(items: I) -> u64 {
    let mut n = 0u64;
    for x in items { n = n + x; }
    n
}
";

fn dependency(dir: &PathBuf, source: &str) -> PathBuf {
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    std::fs::write(dir.join("dep.rs"), source).expect("the dependency");
    let (code, _, stderr) = run(&[
        "--crate-name".as_ref(),
        "dep".as_ref(),
        "--edition=2024".as_ref(),
        "--crate-type".as_ref(),
        "lib".as_ref(),
        "--emit=dep-info,metadata,link".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        dir.join("dep.rs").as_os_str(),
    ]);
    assert_eq!(code, Some(0), "the dependency compiles:\n{stderr}");
    out
}

fn program(dir: &PathBuf, out: &PathBuf, source: &str) -> (Option<i32>, String, String) {
    std::fs::write(dir.join("app.rs"), source).expect("the program");
    let binary = dir.join("app");
    let (code, stdout, stderr) = run(&[
        "--crate-name".as_ref(),
        "app".as_ref(),
        "--edition=2024".as_ref(),
        "--out-dir".as_ref(),
        out.as_os_str(),
        "-o".as_ref(),
        binary.as_os_str(),
        "-L".as_ref(),
        format!("dependency={}", out.display()).as_ref(),
        "--extern".as_ref(),
        format!("dep={}", out.join("libdep.rlib").display()).as_ref(),
        dir.join("app.rs").as_os_str(),
    ]);
    if code != Some(0) {
        return (code, stdout, stderr);
    }
    let ran = Command::new(&binary).output().expect("the program runs");
    (ran.status.code(), String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

/// The side file carries the loop's body rather than withholding it by name.
#[test]
fn the_side_body_file_carries_a_loop_over_a_type_parameter() {
    let dir = scratch("side");
    let out = dependency(&dir, DEP);
    let text = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(text.lines().any(|line| line.starts_with("body\ttotal\t")), "the body crossed: {text}");
    assert!(
        !text.lines().any(|line| line.starts_with("withheld\ttotal\t")),
        "and is not withheld for the loop: {text}"
    );
}

/// A program that calls a carried generic whose body walks its parameter: the
/// dependent instantiates the iterator at the concrete type and prints rustc's
/// answer.
#[test]
fn a_program_runs_a_carried_loop_over_a_type_parameter() {
    let dir = scratch("runs");
    let out = dependency(&dir, DEP);
    let app = "fn main() {\n    println!(\"{}\", dep::total(dep::Counter { at: 1, end: 5 }));\n}\n";
    let (code, stdout, stderr) = program(&dir, &out, app);
    assert_eq!(code, Some(0), "the program compiles and runs:\n{stderr}");
    assert_eq!(stdout, "10\n", "the loop ran and summed rustc's answer");
}

/// `quote`'s `TokenStreamExt::append_all` shape: a generic trait method calls a
/// private generic nested function with `iter.into_iter()`, and that function
/// walks its own `I: Iterator` parameter by value.
const APPEND_DEP: &str = "\
pub struct Sink {
    pub total: u64,
}

pub trait Item {
    fn emit(&self, sink: &mut Sink);
}

pub trait Append {
    fn append_all<I>(&mut self, iter: I)
    where
        I: IntoIterator,
        I::Item: Item;
}

impl Append for Sink {
    fn append_all<I>(&mut self, iter: I)
    where
        I: IntoIterator,
        I::Item: Item,
    {
        do_append_all(self, iter.into_iter());

        fn do_append_all<I>(sink: &mut Sink, iter: I)
        where
            I: Iterator,
            I::Item: Item,
        {
            for item in iter {
                item.emit(sink);
            }
        }
    }
}
";

#[test]
fn a_carried_trait_method_with_a_nested_generic_fn_and_loop_runs() {
    let dir = scratch("append-all");
    let out = dependency(&dir, APPEND_DEP);
    let app = "\
use dep::Append;

struct Num(u64);

impl dep::Item for Num {
    fn emit(&self, sink: &mut dep::Sink) {
        sink.total = sink.total + self.0;
    }
}

fn main() {
    let mut sink = dep::Sink { total: 0 };
    sink.append_all(vec![Num(2), Num(3)]);
    println!(\"{}\", sink.total);
}
";
    let (code, stdout, stderr) = program(&dir, &out, app);
    assert_eq!(code, Some(0), "the program compiles and runs:\n{stderr}");
    assert_eq!(stdout, "5\n", "the carried loop summed rustc's answer");
}


/// The same carried `append_all` shape called with a *borrowed* vector: the
/// inferred iterator type settles to `&Vec<T>`, and the nested helper's
/// `IntoIterator::IntoIter` projection has to normalize to the borrowed walk
/// rather than reaching the instance as an open generic.
#[test]
fn a_carried_trait_method_reached_with_a_borrowed_vec_runs() {
    let dir = scratch("append-all-borrowed");
    let out = dependency(&dir, APPEND_DEP);
    let app = "\
use dep::Append;

struct Num(u64);

impl dep::Item for Num {
    fn emit(&self, sink: &mut dep::Sink) {
        sink.total = sink.total + self.0;
    }
}

impl<'a> dep::Item for &'a Num {
    fn emit(&self, sink: &mut dep::Sink) {
        (**self).emit(sink);
    }
}

fn main() {
    let items = vec![Num(2), Num(3)];
    let mut sink = dep::Sink { total: 0 };
    sink.append_all(&items);
    println!(\"{}\", sink.total);
}
";
    let (code, stdout, stderr) = program(&dir, &out, app);
    assert_eq!(code, Some(0), "the program compiles and runs:\n{stderr}");
    assert_eq!(stdout, "5\n", "the carried loop summed rustc's answer");
}

/// `for x in it` where `it: &mut I` and `I: Iterator<Item = u32>`: rustc's
/// `impl<I: Iterator + ?Sized> Iterator for &mut I` makes the loop bind `u32`,
/// so the body checks with its parameters open and the bound call steps through
/// the reference rather than a copy of the pointee.
#[test]
fn a_carried_loop_over_a_mutably_borrowed_iterator_runs() {
    let dep = "\
pub fn hint<I: Iterator<Item = u32>>(it: &mut I) -> u32 {
    let mut n = 0u32;
    for x in it { n += x; }
    n
}

pub fn go<I: Iterator<Item = u32>>(it: I) -> u32 {
    let mut it = it;
    hint(&mut it)
}
";
    let dir = scratch("mut-ref-iter");
    let out = dependency(&dir, dep);
    let text = std::fs::read_to_string(out.join("libdep.bmeta")).expect("the side file");
    assert!(text.lines().any(|line| line.starts_with("body\thint\t")), "the body crossed: {text}");
    assert!(
        !text.lines().any(|line| line.starts_with("withheld\thint\t")),
        "and is not withheld: {text}"
    );
    let app = "fn main() {\n    println!(\"{}\", dep::go(vec![1u32, 2, 3].into_iter()));\n}\n";
    let (code, stdout, stderr) = program(&dir, &out, app);
    assert_eq!(code, Some(0), "the program compiles and runs:\n{stderr}");
    assert_eq!(stdout, "6\n", "the loop summed rustc's answer");
}
