// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// The brief's program without the second borrow: `&&mut m` is `&(&mut m)` and the
// loan of `m` is held by `d` alone, so it is a program rustc runs. Reading through
// `d` must still work, which is the path `exclusive_borrow_under_a_second_reference.rs`
// refuses one line later.
// ---
fn main() {
    let mut m = 1u8;
    let d = &&mut m;
    println!("{}", d);
}
