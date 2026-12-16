// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// Promoted from `refuse` by the change that built the name (BUST-656): the case
// outgrew its row, so the header flips in the pull request that implemented the
// surface rather than waiting for the writer — the scoreboard marks it `promote`
// until master re-records it.
//
// `slice::from_raw_parts(*const T, usize)` builds a slice from an address and a
// length with no place behind it, and this build's references carry the place they
// borrow. What answers it is the value shape: `&[T]` is already a pointer beside a
// length, so the pair is the pointer's own value and the length, lowered rather than
// called. ryu's `Buffer::format_finite` writes the same call
// (`slice::from_raw_parts(self.bytes.as_ptr()…, n)`), and
// `corpus/slice/from_raw_parts.rs` is the wide case over every position an address
// arrives from — a parameter, `.add`, a `MaybeUninit<u8>` array, a `u16` buffer and
// a `&T` the call coerces.
// ---
fn first(bytes: &[u8]) -> u8 {
    // Bound first: an index into the call's own temporary is a separate wall this
    // build still refuses, and this case is about the constructor rather than
    // about the temporary.
    let window = unsafe { std::slice::from_raw_parts(bytes.as_ptr(), 1) };
    unsafe { *window.get_unchecked(0) }
}

fn main() {
    println!("{}", first(&[7u8, 8]));
}
