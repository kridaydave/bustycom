// kind = "pass"
// stdout = "102030405060708 807060504030201\n102030405060708 807060504030201\n12 12 18 18\n-2 -2 -2\n1234 1234 3412\nfffffffffffffffe -2\n0102030405060708090a0b0c0d0e0f10 100f0e0d0c0b0a09 807060504030201\n102030405060708 90a0b0c0d0e0f10\n90a0b0c0d0e0f10\n8\n"
// exit = 0
// ---
// rustc's byte-order conversions of an integer value, `to_le` and `to_be` beside
// the `from_le` and `from_be` they undo. `zmij` writes
// `(70 - ((x.to_le() << 1) | 1).leading_zeros() as usize) / 8` to count the bytes
// before the first non-zero one, and every width of the method table has to answer
// it: `to_le`/`to_be` were the two rows the table did not carry.
//
// What the lines pin, in order:
//
// - the brief's value, `0x0102030405060708u64`, which rustc reads as
//   `102030405060708` in little-endian and `807060504030201` in big-endian, and
//   the same two through `from_le`/`from_be`;
// - `u8`: a one-byte conversion is the identity on both sides and on both
//   spellings, which is the row a table built from `bits() - 8` would drop;
// - `i8`: the same identity on a signed one-byte width;
// - `u16` big-endian bytes beside the two converted values;
// - `i64`: `-2` keeps its sign, and its big-endian bytes are the all-ones word
//   ending in `fe`;
// - `u128`: the whole sixteen bytes, then the conversion as a high/low `u64` pair,
//   then the round trip through `from_be`, then `from_le_bytes` of the
//   little-endian bytes — the 128-bit path is the one a per-width table is most
//   likely to be missing;
// - finally `zmij`'s expression itself, which counts 8 bytes to the first one in
//   `0x…08`.
fn show1(b: [u8; 1]) { print!("{:02x}", b[0]); }
fn show2(b: [u8; 2]) { let mut i = 0; while i < 2 { print!("{:02x}", b[i]); i += 1; } }
fn show8(b: [u8; 8]) { let mut i = 0; while i < 8 { print!("{:02x}", b[i]); i += 1; } }
fn show16(b: [u8; 16]) { let mut i = 0; while i < 16 { print!("{:02x}", b[i]); i += 1; } }

fn main() {
    let v: u64 = 0x0102030405060708;
    println!("{:x} {:x}", v.to_le(), v.to_be());
    println!("{:x} {:x}", u64::from_le(v), u64::from_be(v));

    show1(0x12u8.to_le_bytes());
    print!(" ");
    show1(0x12u8.to_be_bytes());
    println!(" {} {}", 0x12u8.to_le(), 0x12u8.to_be());

    println!("{} {} {}", (-2i8).to_le(), (-2i8).to_be(), i8::from_be(-2));

    show2(0x1234u16.to_be_bytes());
    println!(" {:x} {:x}", 0x1234u16.to_le(), 0x1234u16.to_be());

    show8((-2i64).to_be_bytes());
    println!(" {}", (-2i64).to_le());

    let big: u128 = 0x0102030405060708090a0b0c0d0e0f10;
    show16(big.to_be_bytes());
    let swapped: u128 = big.to_be();
    println!(" {:x} {:x}", (swapped >> 64) as u64, swapped as u64);
    println!("{:x} {:x}", (u128::from_be(swapped) >> 64) as u64, u128::from_be(swapped) as u64);
    println!("{:x}", u128::from_le_bytes(big.to_le_bytes()) as u64);

    let x: u64 = 0x0102030405060708;
    println!("{}", (70 - ((x.to_le() << 1) | 1).leading_zeros() as usize) / 8);
}
