// kind = "pass"
// stdout = "23\n23\n15\n255\n"
// exit = 0
//
// A const argument written as an expression in braces: a literal, arithmetic
// over a module constant, and a primitive's associated constant, each folded
// where the argument is read.
// ---
pub const LIMIT: usize = 39;
pub fn enc<const OFFSET: usize>(n: u64) -> usize { OFFSET + n as usize }
pub fn main() {
    println!("{}", enc::<{ 23 }>(0));
    println!("{}", enc::<{ LIMIT - 16 }>(0));
    println!("{}", enc::<{ 2 + 3 * 4 }>(1));
    println!("{}", enc::<{ u8::MAX as usize }>(0));
}
