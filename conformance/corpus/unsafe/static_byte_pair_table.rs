// kind = "pass"
// stdout = "12336\n12338\n10\n"
// exit = 0
// ---
// itoa's two-digit lookup table: a `#[repr(C, align(2))]` wrapper struct around
// a byte array, a `static` initialised from a byte-string literal (`*b"0001…"`),
// and the pair read back with two `get_unchecked` calls at `pair * 2` and `pair *
// 2 + 1`. The alignment is the table's promise that a pair is one 16-bit read;
// the arithmetic that forms the pair is what a formatter emits two digits from.
#[repr(C, align(2))]
struct DecimalPairs([u8; 10]);

static DECIMAL_PAIRS: DecimalPairs = DecimalPairs(*b"0001020304");

fn pair_at(pair: usize) -> u16 {
    let a = unsafe { *DECIMAL_PAIRS.0.get_unchecked(pair * 2) };
    let b = unsafe { *DECIMAL_PAIRS.0.get_unchecked(pair * 2 + 1) };
    (a as u16) * 256 + b as u16
}

fn main() {
    println!("{}", pair_at(0));
    println!("{}", pair_at(2));
    println!("{}", DECIMAL_PAIRS.0.len());
}
