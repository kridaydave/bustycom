// kind = "error"
// code = "E0133"
// ---
// `get_unchecked` is an `unsafe` operation for the same reason a raw read is: the
// caller, not the compiler, has promised the index is in bounds.
fn first(s: &[u8]) -> u8 {
    *s.get_unchecked(0)
}

fn main() {
    let a = [1u8, 2];
    println!("{}", first(&a));
}
