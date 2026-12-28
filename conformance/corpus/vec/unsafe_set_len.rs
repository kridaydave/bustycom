// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// ---
// `Vec::set_len` writes the vector's length word directly; on a `u8` vector
// this shrinks without a drop.
fn main() {
    let mut v = vec![1u8, 2u8];
    unsafe {
        v.set_len(1);
    }
    println!("{}", v.len());
}
