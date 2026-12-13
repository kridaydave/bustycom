// kind = "pass"
// stdout = "true\nfalse\ntrue\n"
// exit = 0
//
// One type, two `PartialEq` impls: the derived `PartialEq<Self>` and the argued
// `impl PartialEq<Mask> for Flag`. rustc is not in conflict here — the impls differ
// in their trait argument — and selects between them by the *right* operand's type,
// so comparing two flags answers from the derive and comparing a flag with a mask
// from the argued impl.
//
// Two mistakes this pins. Selecting a method by trait name and self type alone took
// the `eq(&self, other: &Mask)` body for a flag-to-flag comparison and read a
// `Mask`'s byte out of a zero-sized `&Flag`: a program that ran and segfaulted
// rather than refusing. And an argued impl beside a derived one is not a coherence
// conflict, so the pair must compile at all.
// ---
#[derive(Copy, Clone, PartialEq)]
struct Flag;

#[derive(Copy, Clone)]
struct Mask {
    bits: u8,
}

impl PartialEq<Mask> for Flag {
    fn eq(&self, other: &Mask) -> bool {
        other.bits == 1
    }
}

fn main() {
    let f = Flag;
    println!("{}", f == Flag);
    println!("{}", f == Mask { bits: 2 });
    println!("{}", f == Mask { bits: 1 });
}
