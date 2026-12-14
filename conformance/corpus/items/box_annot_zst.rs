// kind = "pass"
// stdout = "x 0\n"
// exit = 0
//
// A written `Box<Marker>` of a zero-sized type compiles, as it does in rustc: the
// box is one word holding an aligned address, no block is allocated behind it, and
// the value it points at has no bytes. This case asked for `BUSTY002` until the
// zero-sized box was implemented; the promotion is the same file changing verdict.
// ---
struct Marker;

fn main() {
    let b: Box<Marker> = Box::new(Marker);
    println!("x {}", std::mem::size_of_val(&*b));
}
