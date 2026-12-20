// kind = "pass"
// stdout = "true false\ntrue false\ntrue false\nfalse false\ntrue false true\nfalse true\ntrue false true\n"
// exit = 0
//
// TLDR: `Option<&OsStr>` against a bare `None`, in every position a caller writes
// one — a local, a variant constructor, a struct field, a function's answer — and
// `None` on either side of the operator.
//
// `Option<&OsStr>` is the niched pair (`OptRef`: the two words `&OsStr` is, with the
// tag in the null data word), while `None` on its own carries an *open* payload
// element. The two spellings are one type in rustc (`Option<T>` for one `T`), so
// every row here is rustc's own answer, and until this case each of them was refused
// as `can't compare Option<&{struct}> with Option<{generic}>` — a name the program
// never wrote. The `Some(..) == Some(..)` pair, `None == None` and `Option<&str>`
// against `None` were already right, which is why the rows here keep a `Some` beside
// each `None`: the tag is what decides, and the row that only asks "is it None" can
// pass while the payload comparison is broken.
//
// The last row is clap's shape: `check_terminator` compares the value it read with
// `None` and with the `Some(OsStr::new("term"))` it would build for the same text,
// so a `Some` side that text-compares the pair is part of the same answer.
// ---
use std::ffi::{OsStr, OsString};

struct Terminator {
    arg: Option<&'static OsStr>,
}

fn terminator(name: &'static str) -> Option<&'static OsStr> {
    match name {
        "-" => None,
        other => Some(OsStr::new(other)),
    }
}

fn main() {
    let none: Option<&OsStr> = None;
    println!("{} {}", none == None, none != None);
    let made = OsStr::new("x");
    println!("{} {}", Some(made) != None, Some(made) == None);
    println!("{} {}", None == none, None != none);
    println!("{} {}", none == Some(made), None == Some(made));
    let term = Terminator { arg: None };
    let set = Terminator { arg: Some(OsStr::new("term")) };
    println!("{} {} {}", term.arg == None, set.arg == None, set.arg != None);
    let owned = OsString::from("term");
    let held: Option<&OsStr> = Some(owned.as_os_str());
    println!("{} {}", held == None, held != None);
    let parsed = terminator("-");
    let named = terminator("term");
    println!("{} {} {}", parsed == None, named == None, named == Some(OsStr::new("term")));
}
