// `join` over elements whose text is reached through `Borrow<str>` —
// clap_builder's `args_missing_help.join(", ")` over `Vec<Id>`
// (`src/builder/command.rs:4700`), where `Id` is `pub struct Id(Str)` with
// `impl std::borrow::Borrow<str> for Id { fn borrow(&self) -> &str { self.as_str() } }`.
// rustc's `[T]::join` is `impl<S: Borrow<str>> Join<&str> for [S]`, so the text of
// an element that is not itself text is whatever the call answers — a stride walk
// over the element's own words would read the newtype's payload as a `&str` pair.
//
// The receiver has four spellings here (a `Vec`, an array, a slice, a chain's
// collected answer), the empty and single-element cases (no separator), and the
// element whose `Borrow<str>` and `Deref<Target = str>` disagree — rustc joins the
// `Borrow` answer, because that is the bound. A `Vec<String>` sits beside them: a
// text element still reads its own bytes where it sits.

use std::borrow::Borrow;
use std::ops::Deref;

struct Id(String);

impl AsRef<str> for Id {
    fn as_ref(&self) -> &str { &self.0 }
}

impl Borrow<str> for Id {
    fn borrow(&self) -> &str { self.as_ref() }
}

struct Split {
    borrowed: String,
    derefed: String,
}

impl Borrow<str> for Split {
    fn borrow(&self) -> &str { &self.borrowed }
}

impl Deref for Split {
    type Target = str;
    fn deref(&self) -> &str { &self.derefed }
}

fn main() {
    let ids = vec![Id(String::from("alpha")), Id(String::from("beta"))];
    println!("{}", ids.join(", "));

    let array = [Id(String::from("x")), Id(String::from("y"))];
    println!("{}", array.join("+"));

    let head: &[Id] = &ids[..];
    println!("{}", head.join("-"));

    let none: Vec<Id> = Vec::new();
    println!("[{}]", none.join(","));

    let one = vec![Id(String::from("only"))];
    println!("[{}]", one.join(","));

    let numbers = [3u32, 41, 592];
    let rendered = numbers.iter().map(|n| Id(n.to_string())).collect::<Vec<Id>>();
    println!("{}", rendered.join(", "));

    let split = vec![Split { borrowed: String::from("BORROW"), derefed: String::from("DEREF") }];
    println!("{}", split.join(""));
}
