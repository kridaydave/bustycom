// kind = "error"
// code = "E0507"
// ---
//
// A read of an element out of a borrowed vector, where the element is the body's own
// parameter: `fn take<T>(v: &Vec<T>) -> T { v[0] }`. rustc refuses it — the element
// cannot be known to be `Copy` — and its code is what this build now emits, instead of
// `E0308 expected u8, found {type parameter}`, a type error against a type the program
// never wrote.
fn take<T>(v: &Vec<T>) -> T {
    v[0]
}

fn main() {
    let v = vec![7u8, 8u8];
    println!("{}", take(&v));
}
