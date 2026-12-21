// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// The pair `two_exclusive_borrows_of_one_place.rs` refuses, with nothing reading
// `d` after the second borrow: the first loan's region ends at `*d = 5`, so the
// second `&mut m` is the only live one and rustc runs the program. This is the
// over-refusal a rule that looks at the borrows alone would make.
// ---
fn main() {
    let mut m = 1u8;
    let d = &mut m;
    *d = 5;
    let e = &mut m;
    *e = 7;
    println!("{}", m);
}
