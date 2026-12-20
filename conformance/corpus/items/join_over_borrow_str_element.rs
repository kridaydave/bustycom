// kind = "pass"
// stdout = "borrowed a, b\narray p+q\nslice a-b\nempty []\none [only]\nchain <1>, <22>\nborrow wins BORROW\nstrings ada, bob\nrefs a-b\n"
// exit = 0
//
// `join` over elements whose text their own bytes are not: rustc's `[T]::join`
// is `impl<S: Borrow<str>> Join<&str> for [S]`, so `Vec<Id>` joins — which is
// `clap_builder`'s `args_missing_help.join(", ")` over `Vec<Id>`
// (`src/builder/command.rs:4700`), where `Id` is a newtype whose words are not
// text. The element's text is what `Borrow::borrow` answers, and it is a call per
// element, not a stride read: `Id`'s own bytes read as a `&str` pair are its
// payload's, which is the garbage a two-word walk prints.
//
// Every shape of the receiver is here — a `Vec`, an array, a slice, a chain's
// collected answer (the wall's own site), an empty sequence and a single element
// (no separator). `Borrow wins` is the one that decides the mechanism: a type
// whose `Borrow<str>` and `Deref<Target = str>` disagree must join the `Borrow`
// answer, because `join`'s bound is `Borrow<str>` and nothing in the impl
// dereferences. A `Vec<String>` and a `Vec<&str>` sit beside them: those read
// their elements' bytes where they sit and must keep reading them.
// ---
use std::borrow::Borrow;
use std::ops::Deref;

struct W(String);

impl Borrow<str> for W {
    fn borrow(&self) -> &str {
        &self.0
    }
}

struct Disagree {
    borrowed: String,
    derefed: String,
}

impl Borrow<str> for Disagree {
    fn borrow(&self) -> &str {
        &self.borrowed
    }
}

impl Deref for Disagree {
    type Target = str;

    fn deref(&self) -> &str {
        &self.derefed
    }
}

fn main() {
    let v = vec![W("a".into()), W("b".into())];
    println!("borrowed {}", v.join(", "));

    let arr = [W("p".into()), W("q".into())];
    println!("array {}", arr.join("+"));

    let head = &v[..];
    println!("slice {}", head.join("-"));

    let empty: Vec<W> = Vec::new();
    println!("empty [{}]", empty.join(","));

    let one = vec![W("only".into())];
    println!("one [{}]", one.join(","));

    let sizes = [1u32, 22];
    println!("chain {}", sizes.iter().map(|n| W(format!("<{n}>"))).collect::<Vec<W>>().join(", "));

    let mixed = vec![Disagree { borrowed: "BORROW".to_string(), derefed: "DEREF".to_string() }];
    println!("borrow wins {}", mixed.join(", "));

    let strings: Vec<String> = vec!["ada".to_string(), "bob".to_string()];
    println!("strings {}", strings.join(", "));

    let refs = ["a", "b"];
    println!("refs {}", refs.join("-"));
}
