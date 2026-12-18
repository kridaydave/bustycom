// kind = "pass"
// stdout = "false true false true\nfalse true false true\ngreater\nfalse true\nfalse true\nfalse true\nfalse true\ntrue false\ntrue false\ntrue false\nfalse true greater\nfalse true\nfalse true\nfalse true\n"
// exit = 0
//
// A sequence's order over a scalar element wider than a byte was the element's
// **bytes** read low-first, which on this little-endian host calls 256 less than
// 2 (`busty_elem_cmp`'s fallthrough was `memcmp` over the stride). Every width is
// its own line because the defect was above byte 0 and nothing else: `u16`, `u32`
// four operators, the same `u32` pair as `Ord::cmp` (a second door to the one
// kernel), a pair whose first element agrees so byte 1 decides, `u64` and `usize`
// against 2**32, `i32` at 256, `i32` below zero (`-256` against `-1`), `i32::MIN`,
// and `i64` below `-2**32`. A `char` is a `u32` whose order is its code point, so
// `U+0100` sorts above `a` and `U+1F600` above `U+00E9`.
//
// The last two lines are the widths the byte comparison happened to get right —
// `u8` and `bool` — so a change that made the shared comparator worse would show
// here rather than pass.
//
// The case that was here before this one, `items/cmp_vec_order.rs`, ordered
// `u8` and `i32` values below 256 and stayed green through the whole defect.
// ---
use std::cmp::Ordering;

fn word(o: Ordering) -> &'static str {
    match o {
        Ordering::Less => "less",
        Ordering::Equal => "equal",
        Ordering::Greater => "greater",
    }
}

fn main() {
    let a16: Vec<u16> = vec![256u16];
    let b16: Vec<u16> = vec![2u16];
    println!("{} {} {} {}", a16 < b16, a16 > b16, a16 <= b16, a16 >= b16);

    let a32: Vec<u32> = vec![256u32];
    let b32: Vec<u32> = vec![2u32];
    println!("{} {} {} {}", a32 < b32, a32 > b32, a32 <= b32, a32 >= b32);
    println!("{}", word(a32.cmp(&b32)));

    let p32: Vec<u32> = vec![1u32, 256u32];
    let q32: Vec<u32> = vec![1u32, 2u32];
    println!("{} {}", p32 < q32, p32 > q32);

    let a64: Vec<u64> = vec![4294967296u64];
    let b64: Vec<u64> = vec![1u64];
    println!("{} {}", a64 < b64, a64 > b64);

    let au: Vec<usize> = vec![4294967296usize];
    let bu: Vec<usize> = vec![1usize];
    println!("{} {}", au < bu, au > bu);

    let ai: Vec<i32> = vec![256i32];
    let bi: Vec<i32> = vec![2i32];
    println!("{} {}", ai < bi, ai > bi);
    let an: Vec<i32> = vec![-256i32];
    let bn: Vec<i32> = vec![-1i32];
    println!("{} {}", an < bn, an > bn);
    let amin: Vec<i32> = vec![-2147483648i32];
    let one: Vec<i32> = vec![1i32];
    println!("{} {}", amin < one, amin > one);

    let al: Vec<i64> = vec![-4294967296i64];
    let bl: Vec<i64> = vec![-1i64];
    println!("{} {}", al < bl, al > bl);

    let ac: Vec<char> = vec!['\u{100}'];
    let bc: Vec<char> = vec!['a'];
    println!("{} {} {}", ac < bc, ac > bc, word(ac.cmp(&bc)));
    let ascii: Vec<char> = vec!['\u{1F600}'];
    let el: Vec<char> = vec!['\u{e9}'];
    println!("{} {}", ascii < el, ascii > el);

    let a8: Vec<u8> = vec![255u8];
    let b8: Vec<u8> = vec![2u8];
    println!("{} {}", a8 < b8, a8 > b8);
    let at: Vec<bool> = vec![true];
    let bt: Vec<bool> = vec![false];
    println!("{} {}", at < bt, at > bt);
}
