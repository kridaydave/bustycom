// kind = "pass"
// stdout = "13330 -16777217\n67305985\n4 3 2 1\n1 2 3 4\n16909060 16909060\n-1\n258\n1 8\n"
// exit = 0
//
// The byte-order conversions: `swap_bytes`, both `to_*_bytes` spellings and the
// associated functions `u32::from_le_bytes`/`from_be_bytes` beside them.
// ---
// The byte-order conversions: `swap_bytes`, both `to_*_bytes` spellings and the
// associated functions `u32::from_le_bytes`/`from_be_bytes` beside them.
fn main() {
    println!("{} {}", 0x1234u16.swap_bytes(), (-2i32).swap_bytes());
    println!("{}", 0x0102_0304u32.swap_bytes());
    let le = 0x0102_0304u32.to_le_bytes();
    let be = 0x0102_0304u32.to_be_bytes();
    println!("{} {} {} {}", le[0], le[1], le[2], le[3]);
    println!("{} {} {} {}", be[0], be[1], be[2], be[3]);
    println!("{} {}", u32::from_le_bytes(le), u32::from_be_bytes(be));
    println!("{}", i32::from_le_bytes([0xff, 0xff, 0xff, 0xff]));
    println!("{}", u64::from_be_bytes([0, 0, 0, 0, 0, 0, 1, 2]));
    let w = 0x0102_0304_0506_0708u64.to_be_bytes();
    println!("{} {}", w[0], w[7]);
}
