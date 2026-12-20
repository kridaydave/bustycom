// kind = "error"
// code = "E0716"
//
// The same iterator bound to a name first: rustc refuses this at the `let`, because
// a `let` extends only the borrow its initialiser *writes*, never a temporary a
// method receiver reads through — `vec![7u8].iter().enumerate()` names a vector the
// statement frees, and the binding is read by the next statement's loop.
//
// This build accepted the program and printed `0 48`: the chain materialised the
// pair vector out of the temporary's slots and the loop then read the freed buffer.
// The refusal is rustc's code and rustc's sentence, reported at the temporary. It is
// the same rule that already refused `let it = vec![7u8].iter();`, one shape wider:
// `enumerate`'s item is the pair `(usize, &u8)`, and an address inside a pair dies
// with the buffer exactly as a bare `&u8` does.
//
// The head spelling of the same walk is `for_head_temporary_u8`, and it runs: a
// `for` head keeps its temporary until the loop ends, which is why the two
// spellings differ in rustc too.
// ---
fn main() {
    let it = vec![7u8].iter().enumerate();
    for (i, x) in it {
        println!("{} {}", i, x);
    }
}
