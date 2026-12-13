// kind = "pass"
// stdout = "3 97 98 99\n"
// exit = 0
//
// A `&[u8; N]` static: the literal's bytes are read-only data and the value is
// their address. The static is materialised in the body that reads it, so the
// address has to come from the bytes rather than from that body — this case only
// pins that the shape initialises at all, and `address.rs` pins the identity.
// ---
static B: &[u8; 3] = b"abc";

fn main() {
    println!("{} {} {} {}", B.len(), B[0], B[1], B[2]);
}
