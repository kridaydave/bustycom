// kind = "pass"
// stdout = "2 2\n1\n1 16 1339673755198158349044581307228491536\n-1\n7\n"
// exit = 0
//
// The byte-order conversions at 128 bits, where a value built at the wrong width is
// no longer hidden by the register: a big-endian read, a little-endian read, a round
// trip through both, and `swap_bytes` applied twice.
// ---
fn main() {
    let a: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2];
    println!("{} {}", u128::from_be_bytes(a), i128::from_be_bytes(a));
    let b: [u8; 16] = [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    println!("{}", u128::from_le_bytes(b));
    let w = 0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10u128.to_be_bytes();
    println!("{} {} {}", w[0], w[15], u128::from_be_bytes(w));
    println!("{}", i128::from_le_bytes([0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]));
    println!("{}", 7i128.swap_bytes().swap_bytes());
}
