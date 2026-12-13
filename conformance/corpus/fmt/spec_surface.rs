// kind = "pass"
// stdout = "ff FF 0xff 0x000000ff\n101 0b101 10 0o10\nffffffff ff 0xffffffffffffff01\n      42|42      |   42   |-0000005\n+7 -7 +1.00 ****42\n3.14     3.14| 0003.142     1.2346e3\n2 4 1.2345e3\n       abc|abc       |ab\n  true|tr     hi|ff\n   42|0x002a|  42   |\n7:ff 1:2|\n1.5 0\n"
// exit = 0
//
// The placeholder's flags, on each value kind this build's runtime has a leaf
// for: the radix digits of an integer and the two's complement a radix other
// than ten prints at the type's own width, `#`'s prefix, `+`'s sign, `0`'s
// zero padding (sign-aware, and it outranks an alignment), a fill character with
// `<`/`>`/`^`, a float's precision and exponent form, and a string's width and
// truncation. Before this case every one of them was refused by name, so the
// bytes are pinned against rustc rather than against this build's own past.
// ---
use std::fmt::{Display, Formatter, Result};

struct Pair(u64, u64);

impl Display for Pair {
    fn fmt(&self, f: &mut Formatter) -> Result {
        write!(f, "{}:{:x}", self.0, self.1)
    }
}

fn main() {
    println!("{:x} {:X} {:#x} {:#010x}", 255u32, 255u32, 255u32, 255u32);
    println!("{:b} {:#b} {:o} {:#o}", 5u8, 5u8, 8u16, 8u16);
    println!("{:x} {:x} {:#x}", -1i32, -1i8, -255i64);
    println!("{:>8}|{:<8}|{:^8}|{:08}", 42, 42, 42, -5);
    println!("{:+} {:+} {:+.2} {:*>6}", 7, -7, 1.0, 42);
    println!("{:.2} {:8.2}| {:08.3} {:12.4e}", 3.14159, 3.14159, 3.14159, 1234.5678);
    println!("{:.0} {:.0} {:e}", 2.5, 3.5, 1234.5);
    println!("{:>10}|{:<10}|{:.2}", "abc", "abc", "abcdef");
    println!("{:>6}|{:.2} {:>6}|{:x?}", true, true, String::from("hi"), 255u32);
    let v = 42u64;
    println!("{v:>5}|{v:#06x}|{v:^7}|");
    println!("{} {:>12}|", Pair(7, 255), Pair(1, 2));
    println!("{:?} {}", 1.5f64, 0u8);
}
