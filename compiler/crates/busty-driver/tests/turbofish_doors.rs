//! The turbofish doors: one program per position a path with written type
//! arguments can stand in, each compiled by `rustc` and by this build.
//!
//! `Checker::refuse_written_type_args` is the rule, and it is one rule. What a
//! door can get wrong is to never ask it: `let mut f = 3; f::<u8> = 4;` printed
//! `4` and `let f = 3u32; f::<u8>.count_ones()` printed `2` while eighteen other
//! positions refused with rustc's `E0109`, and nothing in the repository could
//! see the difference. So the door is a value ([`Position`]) rather than a call
//! site somebody has to remember, and [`shapes`] is a `match` with no catch-all:
//! a door added to `Position` does not compile until it has a program here, and a
//! program this build accepts fails the test.
//!
//! The measured cost is one `rustc` and one `bustc` per cell — 20 cells, ~3 s on
//! one vCPU.

use std::path::PathBuf;
use std::process::Command;

use busty_typeck::Position;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn rustc() -> String {
    std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned())
}

/// One program's shape: extra items above `fn main`, and the lines inside it.
/// Every program starts from `let f = 3u32;`, so a line that declares its own `f`
/// shadows that one.
struct Shape {
    door: &'static str,
    items: &'static str,
    lines: &'static [&'static str],
}

const fn shape(door: &'static str, items: &'static str, lines: &'static [&'static str]) -> Shape {
    Shape { door, items, lines }
}

const VALUE: &[Shape] = &[
    shape("a `let` initialiser", "", &["let _g = f::<u8>;"]),
    shape("a call's argument", "", &["takes(f::<u8>);"]),
    shape("an assignment's right side", "", &["let mut g = 0u32;", "g = f::<u8>;"]),
    shape("a `for` bound", "", &["for _i in 0..f::<u8> { }"]),
    shape("a condition", "", &["if f::<u8> > 0 { }"]),
    shape("a tail expression", "", &["f::<u8>"]),
    shape("a negation", "", &["let _x = -f::<u8>;"]),
    shape("a cast", "", &["let _x = f::<u8> as u64;"]),
    shape("an array element", "", &["let _a = [f::<u8>; 1];"]),
    shape("a tuple element", "", &["let _t = (f::<u8>,);"]),
    shape("a struct literal's field", "struct P { x: u32 }", &["let _p = P { x: f::<u8> };"]),
];

const PLACE: &[Shape] = &[
    shape("a shared borrow", "", &["let _r = &f::<u8>;"]),
    shape("a mutable borrow", "", &["let mut f = 3u32;", "let _r = &mut f::<u8>;"]),
    shape("a scrutinee", "", &["match f::<u8> { _ => {} }"]),
    shape("a field's base", "struct S { x: u32 }", &["let f = S { x: 3 };", "let _x = f::<u8>.x;"]),
    shape("an index's base", "", &["let f = [3u32, 4];", "let _x = f::<u8>[0];"]),
    shape("a closure capture", "", &["let c = || &f::<u8>;", "let _ = c();"]),
];

const PLACE_WRITE: &[Shape] = &[shape(
    "an assignment's left side",
    "",
    &["let mut f = 3u32;", "f::<u8> = 4;", "println!(\"{}\", f);"],
)];

const FORMAT_ARG: &[Shape] = &[shape("a formatting argument", "", &["println!(\"{}\", f::<u8>);"])];

const METHOD_RECEIVER: &[Shape] =
    &[shape("a method call's receiver", "", &["let _x = f::<u8>.count_ones();"])];

/// The programs that must be refused, per door. No catch-all, on purpose: this
/// `match` is where a new [`Position`] has to say which source shapes its door is
/// reached by.
fn shapes(pos: Position) -> &'static [Shape] {
    match pos {
        Position::Value => VALUE,
        Position::Place => PLACE,
        Position::PlaceWrite => PLACE_WRITE,
        Position::FormatArg => FORMAT_ARG,
        Position::MethodReceiver => METHOD_RECEIVER,
    }
}

/// The programs that must compile: a written instantiation is what a generic
/// function's turbofish is for, and `None::<T>` is what the option's is for. These
/// are the over-refusal direction of the same rule — a door that asks it too
/// eagerly turns a program rustc accepts into a refusal, and `&g::<u8>` and
/// `E::<u8>::V(1)` were that (`E0618` and the function-item sentence) until their
/// own doors read the list as the one it is — so the shapes this build answers
/// correctly are pinned to stay answered.
const LEGAL: &[Shape] = &[
    shape("a generic function, bound to a name", "fn g<T>(v: T) -> T { v }", &["let h = g::<u8>;", "println!(\"{}\", h(1));"]),
    shape("a generic function, called and read", "fn g<T>(v: T) -> T { v }", &["let n = g::<u8>(3).count_ones();", "println!(\"{}\", n);"]),
    shape("an empty option at a written payload", "", &["let o: Option<u8> = None::<u8>;", "println!(\"{:?}\", o);"]),
    shape("an empty option, borrowed", "", &["let o = &None::<u8>;", "println!(\"{:?}\", o);"]),
    shape("an empty option, sent a method", "", &["let b = None::<u8>.is_none();", "println!(\"{}\", b);"]),
    shape("a unit variant at the enum's written payload", "#[derive(Debug)] enum E<T> { V(T), N }", &["let e: E<u8> = E::N;", "println!(\"{:?}\", e);"]),
    shape("a struct literal at a written payload", "struct S<T> { x: T }", &["let s = S::<u8> { x: 1 };", "println!(\"{}\", s.x);"]),
    // The two shapes that were refused by their own doors on a program rustc
    // accepts (`E0618` and a function-item sentence), and the constructor
    // spelling beside the variant one, which shared the refused door.
    shape("a reference to a generic function item, called", "fn g<T>(v: T) -> T { v }", &["let h = &g::<u8>;", "println!(\"{}\", h(1));"]),
    shape("a reference to a plain function item, called", "fn h(v: u8) -> u8 { v }", &["let p = &h;", "println!(\"{}\", p(1));"]),
    shape("a variant at the enum's written payload, constructed", "enum E<T> { V(T) }", &["let e = E::<u8>::V(1);", "println!(\"{}\", match e { E::V(x) => x });"]),
    shape("a tuple struct at the struct's written payload", "struct S<T>(T);", &["let s = S::<u8>(1);", "println!(\"{}\", s.0);"]),
];

fn program(shape: &Shape) -> String {
    let mut text = String::from("fn takes(_v: u32) {}\n");
    text.push_str(shape.items);
    text.push_str("\nfn main() {\n    let f = 3u32;\n");
    for line in shape.lines {
        text.push_str("    ");
        text.push_str(line);
        text.push('\n');
    }
    text.push_str("}\n");
    text
}

/// `(exit code, first diagnostic code)`. The code is the `E…` in the first
/// `error[…]` line, which both compilers spell the same way.
fn compile(compiler: &str, dir: &std::path::Path, door: &str, source: &str) -> (i32, String) {
    let file = dir.join("probe.rs");
    std::fs::write(&file, source).expect("the program is written out");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(compiler)
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin"])
        .arg(&file)
        .arg("-o")
        .arg(out.join("probe"))
        .current_dir(dir)
        .output()
        .unwrap_or_else(|error| panic!("{compiler} runs ({door}): {error}"));
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    let mut code = String::new();
    for line in stderr.lines() {
        if let Some(open) = line.find("error[E") {
            let rest = &line[open + "error[".len()..];
            if let Some(close) = rest.find(']') {
                code = rest[..close].to_owned();
                break;
            }
        }
    }
    (built.status.code().unwrap_or(-1), code)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-turbofish-doors-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

#[test]
fn every_position_refuses_a_turbofish_on_a_local_the_way_rustc_does() {
    let dir = scratch("refusals");
    let mut cells = 0;
    for pos in Position::ALL {
        let shapes = shapes(pos);
        assert!(!shapes.is_empty(), "{} has no program, so its door is unmeasured", pos.name());
        for shape in shapes {
            let source = program(shape);
            let (_, rustc_code) = compile(&rustc(), &dir, shape.door, &source);
            let (bustc_rc, bustc_code) = compile(&bustc().to_string_lossy(), &dir, shape.door, &source);
            assert_eq!(
                rustc_code, "E0109",
                "the cell for {} is not a negative case any more: rustc answered {rustc_code}",
                shape.door
            );
            assert_ne!(
                bustc_rc, 0,
                "{} through {} is a program rustc refuses (E0109) and this build accepted",
                shape.door,
                pos.name()
            );
            assert_eq!(bustc_code, rustc_code, "{} through {} refused with the wrong code", shape.door, pos.name());
            cells += 1;
        }
    }
    assert!(cells >= 20, "the matrix lost cells: {cells}");
}

#[test]
fn a_written_instantiation_is_still_accepted_where_rustc_accepts_it() {
    let dir = scratch("legal");
    for shape in LEGAL {
        let source = program(shape);
        let (rustc_rc, rustc_code) = compile(&rustc(), &dir, shape.door, &source);
        assert_eq!(rustc_rc, 0, "the cell for {} is not a positive case any more: rustc answered {rustc_code}", shape.door);
        let (bustc_rc, _) = compile(&bustc().to_string_lossy(), &dir, shape.door, &source);
        assert_eq!(bustc_rc, 0, "{} is a program rustc accepts and this build refused", shape.door);
    }
}
