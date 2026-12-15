// kind = "pass"
// stdout = "0 2\n"
// exit = 0
// ---
// The slice half of `zst_array_after_a_layout.rs`: `&[Z]` written after `Z`'s layout
// has been built on demand, which used to be "a slice of the zero-sized type `Z`".
// A zero-sized element has no byte for a slot to address, and both compilers answer
// the same length for it.
struct Z;

struct S {
    a: [u8; core::mem::size_of::<Z>()],
}

fn g(x: &[Z]) -> usize {
    x.len()
}

fn main() {
    let s = S { a: [0u8; 0] };
    println!("{} {}", s.a.len(), g(&[Z, Z]));
}
