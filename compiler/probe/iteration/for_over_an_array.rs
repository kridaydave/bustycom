// `for x in [1u8, 2, 3]`: an array by value in a `for` loop. rustc prints `1 2 3`.
//
// The refusal names the five things this build does iterate, which is what makes it
// actionable rather than mysterious:
//
//   BUSTY002: a `for` loop over `[u8; 3]` (this build iterates `0..n`, `&arr`, a slice,
//   a `Vec`, and a type with its own `impl Iterator`) is not implemented in this build
//
// The green neighbours stay in the program so a fix that only half-works still shows: the
// same array by reference, a slice of it, and a `Vec` all iterate today. `for x in [A, B]`
// is how every "for each variant" loop is written, so this is a drop-in gap and not a
// nicety. The enum element is the separate program beside this one, because it refuses with
// a different sentence — one that is not true of its program.
fn main() {
    for n in [1u8, 2, 3] {
        println!("{}", n);
    }

    let arr = [4u8, 5, 6];
    for n in &arr {
        println!("{}", n);
    }
    let slice: &[u8] = &arr[1..3];
    for n in slice {
        println!("{}", n);
    }
    for n in vec![7u8, 8] {
        println!("{}", n);
    }
    println!("{}", arr.len());
}
