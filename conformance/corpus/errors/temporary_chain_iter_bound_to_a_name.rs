// kind = "error"
// code = "E0716"
//
// `vec![7u8].iter()` bound to a name and walked afterwards: the iterator borrows a
// temporary the statement releases, and rustc refuses the loop's use of it as
// E0716. `for u8` iterated in the head of a `for` is extended to the loop by rustc;
// a `let` binding is not, and this build keeps that refusal.
// ---
fn main() {
    let it = vec![7u8].iter().enumerate();
    for (i, x) in it {
        println!("{} {}", i, x);
    }
}
