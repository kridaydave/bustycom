// kind = "pass"
// stdout = "2\n"
// exit = 0
// ---
// A reference cast to a reference of its own type is the one rename rustc allows
// between fat references: everything else that changes the pointee is E0605.
fn main() {
    let a: [u8; 2] = [1, 2];
    let r: &[u8] = &a;
    let s: &[u8] = r as &[u8];
    println!("{}", s.len());
}
