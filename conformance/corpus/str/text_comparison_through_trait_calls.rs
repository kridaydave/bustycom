// kind = "pass"
// stdout = "false\nfalse\nLess\nSome(Equal)\nGreater\ntrue\n"
// exit = 0
//
// The comparison traits over `str`, written the qualified way. rustc reaches
// `impl PartialEq for str`, `impl Ord for str` and `impl PartialOrd for str`, all
// of which walk the two byte runs; this build carried no row for any of them, so
// each call was refused:
//
//     error[E0277]: the trait bound `str: PartialEq` is not satisfied: `PartialEq::eq` has no impl for it
//
// clap_builder writes them in `builder/str.rs` and `util/id.rs` (28 sites of
// `PartialEq::eq(self.as_str(), other)`), which is why they are here.
//
// The subject is `str` when the argument is the `&str` the method declares — the
// same settle that makes `Debug::fmt(self.0, f)` `str`'s own — and `&str` when
// the arguments are written borrowed (`PartialEq::eq(&a, &a)`), rustc's blanket
// `impl<A: PartialEq<B>> PartialEq<&B> for &A`. Both lines are one answer: the
// byte comparison the `==`, `<` and `>` operators on text already lower, and a
// build that answered only one of them would be reporting two different texts as
// ordered differently.
//
// The last two lines are the orderings that differ from the receiver's own:
// `Some(Equal)` for a string against itself, and `Greater` for `"b"` against
// `"a"`, so an answer that returned the sign of the length or the first byte
// alone fails one of them.
// ---
fn main() {
    let a: &str = "apple";
    let b: &str = "apply";
    println!("{}", PartialEq::eq(a, b));
    println!("{}", PartialEq::ne(a, a));
    println!("{:?}", Ord::cmp(a, b));
    println!("{:?}", PartialOrd::partial_cmp(a, a));
    println!("{:?}", Ord::cmp("b", "a"));
    println!("{}", PartialEq::eq(&a, &a));
}
