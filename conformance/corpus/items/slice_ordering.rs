// kind = "pass"
// stdout = "true false true\ntrue false true\nfalse true true\nfalse false\ntrue false false true\n"
// exit = 0
//
// `a < b` on two `&[u8]`: rustc's `Ord for [A]` is lexicographic, so the answer is
// decided by the first byte the two runs disagree at and, when they agree over the
// shorter one, by the length — the `memcmp` over the shorter run and then the length
// difference this build already walks for `&str`.
//
// Three shapes are pinned, one per line group. A **prefix** is less than what it is a
// prefix of (`[1, 2] < [1, 2, 3]`, and `[1, 2, 3, 4] > [1, 2, 3]`), a pair of
// **equal-length** runs is decided by the bytes that differ (`[1, 2, 3] < [1, 2, 9]`),
// and a pair that is equal byte for byte is neither less nor greater: the orderings that
// hold on it are the or-equal ones, and the strict ones do not. Equality and inequality
// keep the byte walk they had.
//
// The element is one whose bytes are its order — `u8`, and `bool` in the last line, whose
// bytes are `0` and `1` — because this arm is the `memcmp` walk, which is the shorter of
// the two for a one-byte element. A signed or wider element's slices take the sequence
// kernel instead: an `i8`'s `-1` is the byte `255`, and a `u16`'s `256` is `00 01`, which
// a byte order reads as less than `2` — `items/slice_scalar_order_widths.rs` pins those
// widths and both signs against rustc.
// ---
struct Bytes {
    data: [u8; 4],
}

impl Bytes {
    fn whole(&self) -> &[u8] {
        &self.data
    }

    fn two(&self) -> &[u8] {
        &self.data[..2]
    }

    fn three(&self) -> &[u8] {
        &self.data[..3]
    }
}

struct Flags {
    on: [bool; 3],
}

impl Flags {
    fn on(&self) -> &[bool] {
        &self.on
    }
}

fn main() {
    let x = Bytes { data: [1, 2, 3, 4] };
    let y = Bytes { data: [1, 2, 9, 4] };
    println!("{} {} {}", x.two() < x.three(), x.three() < x.two(), x.two() <= x.three());
    println!("{} {} {}", x.three() < y.three(), y.three() < x.three(), x.three() <= x.three());
    println!("{} {} {}", x.three() < x.three(), x.three() >= x.three(), x.whole() > x.three());
    println!("{} {}", x.three() == y.three(), x.whole() != x.whole());
    let flags = Flags { on: [false, true, false] };
    let other = Flags { on: [false, true, true] };
    println!("{} {} {} {}", flags.on() < other.on(), flags.on() == other.on(), flags.on() > other.on(), flags.on() <= other.on());
}
