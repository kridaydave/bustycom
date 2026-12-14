// kind = "error"
// code = "E0133"
//
// A call through an `unsafe fn(..)` pointer is an unsafe operation: the pointer's
// type asks the caller for the block that a safe `fn(..)` pointer does not.
// ---
fn first(haystack: &[u8]) -> Option<usize> {
    Some(haystack.len())
}

fn main() {
    let call: unsafe fn(&[u8]) -> Option<usize> = first;
    println!("{:?}", call(b"abc"));
}
