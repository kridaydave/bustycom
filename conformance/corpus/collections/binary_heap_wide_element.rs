// kind = "pass"
// stdout = "u128: 340282366920938463463374607431768211455 18446744073709551616 5 1 0\nu8: 4 4 3 3 2 2 1 1 1 0 0 0\n"
// exit = 0
//
// The heap's block is strided by the *element's* width, not the machine word's:
// a `u128` slot is sixteen bytes, and reading it as the eight a `usize` occupies
// would sift on half of each element. The same file proves the narrow end — a
// `u8` heap that grows from a capacity of one, which is where the block doubles
// three times — because a width that is right for the widest element and wrong
// for the narrowest is still wrong.
//
// The wide arm is also the ordering the shared comparator had to learn: a
// sixteen-byte unsigned value orders by its highest differing byte, and `memcmp`
// on a little-endian host reads the lowest one first.
// ---
use std::collections::BinaryHeap;

fn main() {
    let mut wide: BinaryHeap<u128> = BinaryHeap::with_capacity(2);
    wide.push(1u128);
    wide.push(340282366920938463463374607431768211455u128);
    wide.push(5u128);
    wide.push(18446744073709551616u128);
    wide.push(0u128);
    print!("u128:");
    while let Some(v) = wide.pop() {
        print!(" {v}");
    }
    println!("");

    let mut narrow: BinaryHeap<u8> = BinaryHeap::with_capacity(1);
    let mut i = 0u8;
    while i < 12u8 {
        narrow.push(i % 5);
        i += 1;
    }
    print!("u8:");
    while let Some(v) = narrow.pop() {
        print!(" {v}");
    }
    println!("");
}
