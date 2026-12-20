// kind = "pass"
// stdout = "true false\ntrue false\ntrue false\ntrue false\ntrue false\ntrue false\ntrue\nfalse\ntrue\n"
// exit = 0
//
// `contains` over every element shape this build can compare, in one walk each:
// numbers, text, bytes, a struct whose `PartialEq` the derive wrote, references
// (compared *at* what they point at, which is rustc's `PartialEq for &T`), an
// array, a slice, an empty sequence and `Vec<&str>`.
//
// The two rules are rustc's two. An element whose value is its bytes — a number,
// a `bool`, a `char`, a float, text — goes through `busty_elem_eq`, the one
// comparison `[T] == [T]` and `Vec::dedup` already ask, so a `Vec<u8>`'s
// `contains(&u8)` is the sequence walk and not a byte-run search under the same
// name (rustc has no such search: its `[u8]::contains` takes a `&u8`). An element
// of a type this crate declares goes through that type's own `PartialEq::eq`,
// which is what makes `Id`, whose words are not its text, answer correctly —
// comparing its bytes would match two different ids that share a layout.
//
// The sequence's element may still be open when the call is checked, which is
// `clap_builder`'s `unroll_args_in_group` (`src/builder/command.rs:5068`, the wall
// this case answers): it binds `let mut args = vec![]` and then asks
// `args.contains(n)`, and the needle's type is what settles the element — exactly
// as a `push` argument does. The negative beside this file is an element with no
// `PartialEq` to reach.
// ---
use std::borrow::Borrow;

#[derive(PartialEq)]
struct Id(&'static str);

impl Borrow<str> for Id {
    fn borrow(&self) -> &str {
        self.0
    }
}

fn main() {
    let numbers = vec![1i64, 2, 3];
    println!("{} {}", numbers.contains(&2), numbers.contains(&9));

    let text: Vec<String> = vec!["a".to_string(), "b".to_string()];
    let b = "b".to_string();
    println!("{} {}", text.contains(&b), text.contains(&"zz".to_string()));

    let bytes: Vec<u8> = vec![7u8, 8, 9];
    println!("{} {}", bytes.contains(&8u8), bytes.contains(&0u8));

    let ids = vec![Id("first"), Id("second")];
    println!("{} {}", ids.contains(&Id("second")), ids.contains(&Id("third")));

    let a = Id("here");
    let c = Id("there");
    let refs = vec![&a, &c];
    let want = &c;
    let missing = Id("gone");
    let nope = &missing;
    println!("{} {}", refs.contains(&want), refs.contains(&nope));

    let array = ["x", "y"];
    let y = "y";
    println!("{} {}", array.contains(&y), array.contains(&"q"));

    let slice: &[i64] = &numbers[..];
    println!("{}", slice.contains(&3));

    let empty: Vec<i64> = vec![];
    println!("{}", empty.contains(&1));

    let words = vec!["alpha", "beta"];
    println!("{}", words.contains(&"beta"));
}
