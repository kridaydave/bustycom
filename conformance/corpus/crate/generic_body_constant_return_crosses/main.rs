// kind = "pass"
// stdout = "7 1 2\n"
// exit = 0
//
// A generic body that **returns a constant**, called across a crate boundary:
// `return 7` at the tail and `return 1` inside an arm. The format spelled a return
// as a local, so `a return of something that is not a local` withheld every body
// with a literal in its tail — ordinary code in every crate.
//
// The constant keeps its type in the record, so a reader cannot default it to
// something the library did not write.
// ---
fn main() {
    println!(
        "{} {} {}",
        helper::literal(1u8),
        helper::early_literal(true, 1u8),
        helper::early_literal(false, 1u8)
    );
}
