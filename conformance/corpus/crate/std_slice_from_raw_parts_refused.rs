// kind = "refuse"
// code = "BUSTY002"
// phrase = "`std::slice` ships as a module and `from_raw_parts` is not built in it yet"
// stdout = "7\n"
// exit = 0
//
// `slice::from_raw_parts(*const T, usize)` is the one std function whose absence is
// a decision: it builds a slice from an address and a length with no place behind
// it, and every reference in this build carries the place it borrows, so the answer
// would walk around the returned-reference rules and hand back a slice nothing
// could prove alive (BUST-346's d8). The wall is stated rather than emitted as
// `E0425 cannot find value`, which claimed a legal program was invalid: ryu's
// `Buffer::format_finite` writes `slice::from_raw_parts(self.bytes.as_ptr()…, n)`.
// ---
fn first(bytes: &[u8]) -> u8 {
    unsafe { *std::slice::from_raw_parts(bytes.as_ptr(), 1).get_unchecked(0) }
}

fn main() {
    println!("{}", first(&[7u8, 8]));
}
