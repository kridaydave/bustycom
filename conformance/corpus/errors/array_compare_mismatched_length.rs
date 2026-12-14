// kind = "error"
// code = "E0277"
//
// Two arrays compare only when they are the *same* array type: `[A; 2]` and
// `[A; 3]` are two types, so rustc's `E0277` is `can't compare `[u8; 2]` with
// `[u8; 3]``. The same code answers the two other refusal shapes an array
// comparison can meet — an array against a slice (`[]` vs `&[u8]`) and an element
// type this build has no comparison for — so a program that guessed a length from
// the other side would print a number here instead of failing.
// ---
fn main() {
    let a = [1u8, 2u8];
    let b = [1u8, 2u8, 3u8];
    println!("{}", a == b);
}
