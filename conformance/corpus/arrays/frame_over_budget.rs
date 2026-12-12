// kind = "refuse"
// stdout = "0 0\n"
// exit = 0
// code = "BUSTY002"
//
// A refusal rustc does NOT make. The header's `stdout` is what rustc prints when it
// runs this program, and the expectation recorded here is this backend's own ceiling,
// not rustc's: rustc frames the two arrays in 2 MiB and runs them, and this build
// refuses them by name at 6,293,080 bytes. It is a deliberate surface loss on our side,
// not a parity case, and it must not be read as one.
//
// Why: this build frames an array value at four times its bytes — measured from the
// emitted prologue, 4.00x — so two 1 MiB arrays need 6,293,080 bytes, past the 5 MiB
// this backend will hold in a default 8 MiB stack once the caller chain has room. The
// alternative is what an `i32` accumulator used to produce here: a frame that wrapped
// to zero, a prologue with no `sub rsp` at all, and stores outside the frame.
// ---
fn main() {
    let a = [0u8; 1048576];
    let b = [0u8; 1048576];
    println!("{} {}", a[0], b[0]);
}
