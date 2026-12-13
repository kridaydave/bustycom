// kind = "refuse"
// stdout = "3\n"
// exit = 0
// code = "BUSTY002"
// phrase = "a type parameter inferred from a vector, slice or array element"
// ---
//
// The same call with the argument list left to inference. rustc settles `T = u8`
// from `&Vec<u8>`, and this build cannot: an element has no shape for an
// inference variable, so the parameter is still open at the coercion and the
// program was `E0308` against `&[{type parameter}]`. Refused by name now, so the
// wall says what it is instead of wearing a type error's code.
//
// The `stdout` and `exit` lines are what rustc does with this program.
fn first<T>(s: &[T]) -> usize {
    s.len()
}

fn main() {
    let v = vec![1u8, 2, 3];
    println!("{}", first(&v));
}
