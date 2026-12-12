// kind = "refuse"
// code = "BUSTY002"
// stdout = "1 1\n"
// exit = 0
//
// The one placement a zero-sized type is still refused in, and the refusal is measured:
// rustc lays `enum E { A(Reset), B }` out as 1 byte, and this build lays a variant's
// payload as a slot, so the same enum came out 4 — a size the two compilers disagree
// about. Refused by name until the tag-and-payload layout knows about zero-sized
// payloads, at which point this case flips to `pass` with its sizes compared.
// ---
#[derive(Copy, Clone)]
struct Reset;

enum E {
    A(Reset),
    B,
}

fn main() {
    let e = E::A(Reset);
    println!(
        "{} {}",
        core::mem::size_of::<E>(),
        match e {
            E::A(_) => 1,
            E::B => 2,
        }
    );
}
