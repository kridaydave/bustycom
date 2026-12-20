// kind = "pass"
// stdout = "\"term\" \"term\" 4\n4 false\ntrue false\ntrue\nyes \"no\"\n2 \"first\" 6\n4 \"term\"\ntrue term 4\ntrue true\n"
// exit = 0
//
// `OsStr` is the borrowed, **unsized** form of `OsString` here, as it is in rustc:
// `OsStr::new` borrows the text it is handed and answers a `&OsStr` — an address
// beside a length over the caller's own bytes — so a value held past the statement
// it was made in still reads them. That is what `clap_builder`'s
// `Self::from_static_ref(OsStr::new(s))` (`src/builder/os_str.rs:69`) asks for, and
// what its `check_terminator` needs to compare two `Option<&OsStr>`.
//
// The rows are rustc's bytes: the borrow's own `Debug`, `len` and `is_empty`; the
// `Deref` view an `OsString` hands out (`as_os_str`), retyped rather than copied;
// equality of two `Option<&OsStr>`, which is the tag beside a pair of words and
// compares the bytes the pair names; `Option::map` over a borrow answering another
// borrow; a struct field of type `&OsStr`; a `Vec<&OsStr>` (a 16-byte element, not
// the one word a reference to a sized type is); `as_encoded_bytes` and
// `to_string_lossy` off the pair; `to_str`/`to_owned`; and the order a `&OsStr`
// compares in, which is the text's.
// ---
use std::ffi::{OsStr, OsString};

struct Terminator {
    arg: &'static str,
    value: &'static OsStr,
}

fn measure(text: &OsStr) -> usize {
    text.len()
}

fn main() {
    let owned = OsString::from("term");
    let made: &OsStr = OsStr::new("term");
    let seen: &OsStr = owned.as_os_str();
    println!("{:?} {:?} {}", made, seen, measure(made));
    let value = String::from("term");
    let held: &OsStr = OsStr::new(value.as_str());
    println!("{} {}", held.len(), held.is_empty());
    let left: Option<&OsStr> = Some(held);
    let right: Option<&OsStr> = Some(OsStr::new("term"));
    println!("{} {}", left == right, left == Some(OsStr::new("other")));
    let later = String::from("term");
    let option = Some(later);
    let mapped: Option<&OsStr> = option.as_ref().map(|s| OsStr::new(s.as_str()));
    println!("{}", mapped == left);
    let terminator = Terminator { arg: "yes", value: OsStr::new("no") };
    println!("{} {:?}", terminator.arg, terminator.value);
    let names: Vec<&OsStr> = vec![OsStr::new("first"), OsStr::new("second")];
    println!("{} {:?} {}", names.len(), names[0], measure(names[1]));
    println!("{} {:?}", held.as_encoded_bytes().len(), held.to_string_lossy());
    println!("{} {} {}", held == seen, held.to_str().unwrap(), held.to_owned().len());
    println!("{} {}", made < OsStr::new("zzz"), OsStr::new("term").to_owned() == owned);
}
