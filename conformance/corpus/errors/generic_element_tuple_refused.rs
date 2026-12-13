// kind = "refuse"
// stdout = "1\n"
// exit = 0
// code = "BUSTY002"
// phrase = "a type parameter inferred from a vector, slice or array element"
// ---
//
// The element is a tuple with the parameter in its first slot, and the call names no
// argument: `T` would have to come from `(u8, u8)`. On `64b1f398` the enumerating
// predicate answered from the element's own variant, saw a tuple, and reported the
// wall as a type error whose two sides print the same text:
//
//     error[E0308]: mismatched types: expected `Vec<{tuple}>`, found `Vec<{tuple}>`
//
// The recursive walk asks the element's arguments instead, so the shape is refused by
// the name of what is missing rather than by a claim that two identical types differ.
fn take<T>(v: Vec<(T, u8)>) -> usize {
    v.len()
}

fn main() {
    let v = vec![(1u8, 2u8)];
    println!("{}", take(v));
}
