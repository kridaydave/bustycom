//! `name @ pattern`: a name bound to the whole value beside a sub-pattern matched
//! against the same value.
//!
//! `proc-macro2`'s lexer writes `Some((newline, ch @ ('\n' | '\r')))` and this
//! build answered it with `BUSTY002 a binding of part of a pattern is not
//! implemented in this build`. The corpus sees the behaviour
//! (`conformance/corpus/expr/at_binding_of_a_parenthesised_or_pattern.rs` and
//! `.../at_binding_of_compound_patterns.rs`); this gate reads the answers
//! themselves, because the shapes a fix is most likely to narrow to are the ones
//! that would still print a plausible line: a fix that answered parentheses alone
//! would refuse `d @ 1..=9` and `single @ 'q'`, and one that bound the name without
//! matching the sub-pattern would take an arm it must not.
//!
//! So the program names the near misses beside the hits: a value that fails the
//! sub-pattern has to reach the arm below it, a `let` head binds both the whole
//! value and its elements, and the `mut` arm writes through the name it bound.
//!
//! The refusals stay reachable: `ref y @ P` is a borrow this build's `@` does not
//! carry, and a sub-pattern that takes an owning part out of the value the name
//! now holds is rustc's partial move (`E0382`) — refused by name here rather than
//! copied into a second owner.

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-at-binding-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Every shape, with the arm each value must reach: `text`'s two line breaks are
/// the crate's own, `1..=9` and `10..=99` are ranges with no parentheses around
/// them, and the near miss (`grade(0)`) is the value the `@` arm must refuse.
const PROGRAM: &str = r#"
fn scan(text: &str) -> i64 {
    let mut count = 0;
    for ch in text.chars() {
        match ch {
            ws @ ('\n' | '\r') => {
                println!("break {:?}", ws);
                count += 1;
            }
            plain @ ('a'..='z') => println!("lower {:?}", plain),
            other => println!("plain {:?}", other),
        }
    }
    count
}

struct Pair {
    left: i32,
    right: i32,
}

enum Shape {
    Dot(i32),
    Named { size: i32 },
}

fn grade(n: i32) -> i64 {
    match n {
        d @ 1..=9 => {
            println!("digit {} {}", d, d * 2);
            1
        }
        big @ 10..=99 => {
            println!("two {}", big);
            2
        }
        _ => 0,
    }
}

fn main() {
    let breaks = scan("a\r\nB");
    println!("breaks {}", breaks);

    let total = grade(4) + grade(42) + grade(0);
    println!("total {}", total);

    let pair = (3i32, 4i32);
    match pair {
        whole @ (a, b) => println!("tuple {} {} {}", whole.0, a, b),
    }

    let p = Pair { left: 7, right: 8 };
    match p {
        q @ Pair { left, .. } => println!("struct {} {}", q.right, left),
    }

    let letter = 'q';
    match letter {
        single @ 'q' => println!("single {:?}", single),
        other => println!("other {:?}", other),
    }

    let nums @ (x, y) = (5, 6);
    println!("let {} {} {}", nums.1, x, y);

    let shape = Shape::Dot(6);
    match shape {
        Shape::Dot(v @ 3..=9) => println!("variant {}", v),
        Shape::Dot(other) => println!("other {}", other),
        Shape::Named { size } => println!("named {}", size),
    }

    let opt = Some(4i32);
    match opt {
        Some(n @ 1..=9) => println!("payload {}", n),
        Some(big) => println!("big {}", big),
        None => println!("none"),
    }

    let d = (2i32, 3i32);
    match d {
        (a @ 1..=2, b) => println!("element {} {}", a, b),
        _ => println!("nope"),
    }

    let words = ["hi", "no"];
    match words[1] {
        word @ "hi" => println!("word {}", word),
        miss @ _ => println!("miss {}", miss),
    }

    let mut blank = '\t';
    match blank {
        name @ (' ' | '\t') => {
            println!("blank {:?}", name);
            blank = '\n';
            println!("now {:?}", blank);
        }
        _ => println!("not blank"),
    }
}
"#;

fn build(dir: &Path, name: &str, source: &str) -> std::process::Output {
    let path = dir.join(name);
    std::fs::write(&path, source).expect("the program is written out");
    Command::new(env!("CARGO_BIN_EXE_bustc"))
        .arg(&path)
        .arg("-o")
        .arg(dir.join(format!("{name}.out")))
        .output()
        .expect("this compiler runs")
}

#[test]
fn a_binding_beside_a_sub_pattern_matches_both() {
    let dir = scratch("run");
    let built = build(&dir, "main.rs", PROGRAM);
    assert!(
        built.status.success(),
        "the compiler refused the program: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.join("main.rs.out")).output().expect("the program runs");
    // rustc's bytes for the same source: the near misses (`grade(0)`, `words[1]`,
    // which the `@` arm must not take) are the lines that prove the sub-pattern
    // was matched and not merely bound.
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "lower 'a'\nbreak '\\r'\nbreak '\\n'\nplain 'B'\nbreaks 2\n\
         digit 4 8\ntwo 42\ntotal 3\ntuple 3 3 4\nstruct 8 7\nsingle 'q'\nlet 6 5 6\n\
         variant 6\npayload 4\nelement 2 3\nmiss no\nblank '\\t'\nnow '\\n'\n",
        "every shape prints what rustc prints: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(ran.status.code(), Some(0), "the program exited cleanly");
}

#[test]
fn a_ref_binding_of_part_of_a_pattern_still_refuses_by_name() {
    let dir = scratch("ref");
    let built = build(
        &dir,
        "byref.rs",
        r#"
fn main() {
    let pair = (1i32, 2i32);
    match pair {
        ref whole @ (a, _) => println!("{} {}", whole.0, a),
    }
}
"#,
    );
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success(), "a `ref` name in an `@` binding is refused: {stderr}");
    assert!(
        stderr.contains("error[BUSTY002]") && stderr.contains("`ref` binding"),
        "refused by code and by the construct it names: {stderr}"
    );
}

#[test]
fn a_sub_pattern_that_takes_an_owning_part_still_refuses_by_name() {
    let dir = scratch("owning");
    let built = build(
        &dir,
        "owning.rs",
        r#"
fn main() {
    let pair = (String::from("a"), 7u8);
    match pair {
        whole @ (name, n) => println!("{} {} {}", whole.0, name, n),
    }
}
"#,
    );
    let stderr = String::from_utf8_lossy(&built.stderr);
    // rustc refuses this program too (`E0382`, a partial move of the binding) and
    // names no surface of its own: the shape is a `@` whose sub-pattern moves a
    // part out of the value the name holds, and this build has no partial move.
    assert!(!built.status.success(), "an owning sub-pattern in an `@` binding is refused: {stderr}");
    assert!(
        stderr.contains("error[BUSTY002]") && stderr.contains("sub-pattern that takes an owning part"),
        "refused by code and by the shape it names: {stderr}"
    );
}
