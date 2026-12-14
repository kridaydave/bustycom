// kind = "error"
// code = "E0133"
//
// The `Result` spelling with the block taken away — a different surface from the
// `Option` row beside it: that one is the checker's method, this one is a body
// spliced into the prelude with `unsafe fn` in its declaration, so each row is the
// only thing that can see its own half.
// ---
fn main() {
    let r: Result<u8, u8> = Ok(9);
    println!("{}", r.unwrap_unchecked());
}
