// `Box<u8>` is a shipped type whose pointee is a primitive, and neither is declared
// here: rustc's E0117, in its sentence for a subject outside the crate.
impl Copy for Box<u8> {}

fn main() {
    println!("{}", 1);
}
