// kind = "pass"
// stdout = "b1442798f49ffb4a 99 418117896572905630\n"
// exit = 0
//
// A `static`'s initialiser reads through a pointer and takes a *field* of what it
// read. `unsafe { *TABLE.as_ptr().add(i) }.hi` is one element of an array constant
// and one named field of that element: the address is the array's own, the offset
// is a constant, and the field sits at the position the element's declaration
// names. `zmij`'s significance table is this shape — a `[uint128; 23]` of `{ hi,
// lo }` read by offset and then by field — and the evaluation used to place the
// element but not its fields, refusing `the field hi, which this evaluation cannot
// place` while the same expression behind a `let` folded.
//
// `SEEDED` pins the scalar form beside it (the element itself, then arithmetic at
// the item), and `FOLDED` pins the same field read inside a `const fn` that a
// `static` calls, so a fold that only worked at the item is not enough here.
// ---
#[derive(Clone, Copy)]
struct Pair {
    hi: u64,
    lo: u64,
}

const TABLE: [Pair; 3] = [
    Pair { hi: 0xaf8e5410288e1b6f, lo: 0x07ecf0ae5ee44dda },
    Pair { hi: 0xb1442798f49ffb4a, lo: 0x99cd11cfdf41779d },
    Pair { hi: 0xb2fe3f0b8599ef07, lo: 0x861fa7e6dcb4aa15 },
];

const SEEDS: [u32; 4] = [11, 22, 33, 44];

const fn fold() -> u64 {
    let mut i = 0;
    let mut acc = 0u64;
    while i < 3 {
        let hi = unsafe { *TABLE.as_ptr().add(i) }.hi;
        let lo = unsafe { *TABLE.as_ptr().add(i) }.lo;
        acc = acc.wrapping_add(hi ^ lo);
        i += 1;
    }
    acc
}

static PICKED: u64 = unsafe { *TABLE.as_ptr().add(1) }.hi;
static SEEDED: u32 = unsafe { *SEEDS.as_ptr().add(2) } * 3;
static FOLDED: u64 = fold();

fn main() {
    println!("{:x} {} {}", PICKED, SEEDED, FOLDED);
}
