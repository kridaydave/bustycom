// kind = "pass"
// stdout = "1 1\n"
// exit = 0
//
// `rest @ ..` inside a pattern whose type fixes a length. The rest is not an
// element, so a pattern of two elements over an array of two is not too long —
// and this build answered `E0527` ("pattern requires 2 elements but array has
// 1/3/4") at every length but two, which is a false statement about a program
// rustc runs. The rest is a subslice of the array now: the first element and the
// one left over, whatever the length.
// ---
fn main() {
    let data = [1i64, 2];
    let [first, rest @ ..] = data;
    println!("{first} {}", rest.len());
}
