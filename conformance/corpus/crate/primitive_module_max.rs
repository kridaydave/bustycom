// kind = "pass"
// stdout = "4294967295\n"
// exit = 0
//
// `core::u32::MAX`: rustc's deprecated spelling of a primitive's own bound, reached
// through the module `core::u32` offers it under. The module is the one memchr
// 2.8.3 uses to answer a `usize` that will not fit a `u32`, and it ships empty until
// a crate names it -- a program that writes `u32` in a type resolves nothing there.
// ---
fn main() {
    let max: u32 = core::u32::MAX;
    println!("{}", max);
}
