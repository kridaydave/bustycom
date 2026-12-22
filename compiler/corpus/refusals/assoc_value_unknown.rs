// `String::nope` names a function that is not there on a type that is: a value path
// over a modelled builtin must resolve the function and say so, not report the type
// as missing. The sentence names both the function and the type.
fn main() {
    let f = String::nope;
    let _ = f;
}
