// kind = "pass"
// stdout = "true\ntrue\nfalse\ntrue\n"
// exit = 0
//
// A crate's own type compared with text, through the impls the type writes.
// clap_builder's `util/id.rs` and `builder/str.rs` write exactly this pair —
// `impl PartialEq<str> for Id` beside `impl PartialEq<&'_ str> for Id` — and its
// six `arg.get_id() == ""` sites in `src/macros.rs` and `sc.get_name() == "help"`
// in `builder/command.rs` are the operator, not the named `eq`.
//
// Before this, the operator refused a program rustc runs:
//
//     error[BUSTY002]: a comparison between `Id` and `&str` (one of them is not text) is not implemented in this build
//
// because `comparable_by_impl` admitted only pairs that name one type, and text
// names no template, so the declared impl was never consulted.
//
// The two spellings pick *different* impls, which is why both are here: `id ==
// "port"` is `Id: PartialEq<&str>`, and `&id == "port"` is rustc's blanket
// `impl<A: ?Sized, B: ?Sized> PartialEq<&B> for &A` over `Id: PartialEq<str>`.
// Both bodies compare the text, so a build that answered with either impl prints
// the same bytes here — `comparison_selects_the_operand_spelling.rs` is the case
// whose bodies disagree.
// ---
struct Id<'s>(&'s str);

impl<'s> Id<'s> {
    fn as_str(&self) -> &str {
        self.0
    }
}

impl<'s> PartialEq<str> for Id<'s> {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl<'s> PartialEq<&'_ str> for Id<'s> {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

fn main() {
    let id = Id("port");
    let empty = "";
    println!("{}", id == "port");
    println!("{}", &id == "port");
    println!("{}", id == empty);
    println!("{}", &id != empty);
}
