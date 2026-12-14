// kind = "error"
// code = "E0308"
//
// An `unsafe fn` item is not a safe function pointer: rustc's "unsafe functions
// cannot be coerced into safe function pointers". The two types differ in the
// contract at the call, and only the direction that asks for less is free.
// ---
unsafe fn second(haystack: &[u8]) -> Option<usize> {
    Some(haystack.len())
}

fn main() {
    let call: fn(&[u8]) -> Option<usize> = second;
    println!("{:?}", call(b"abc"));
}
