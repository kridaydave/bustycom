// kind = "pass"
// stdout = "0 2\n"
// exit = 0
// ---
// An array of a zero-sized type, written *after* something in the same crate has
// forced that type's layout to be built. `size_of::<Z>()` in the field's own array
// length makes `register` push `Z`'s layout on demand, so by the time the signature
// `fn f(x: [Z; 2])` is resolved the layout table is no longer empty — and this build
// used to refuse the array there with "an array of the zero-sized type `Z`", a
// sentence a zero-sized element had outgrown.
//
// The field is `[u8; 0]`, which is what `size_of::<Z>()` is, and printing its length
// is what says the layout was really built rather than the program skipped.
struct Z;

struct S {
    a: [u8; core::mem::size_of::<Z>()],
}

fn f(x: [Z; 2]) -> usize {
    x.len()
}

fn main() {
    let s = S { a: [0u8; 0] };
    let z = [Z, Z];
    println!("{} {}", s.a.len(), f(z));
}
