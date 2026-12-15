// kind = "error"
// code = "E0433"
//
// The other direction of the same rule: `Nope::SigType::from(0)` has the *shape* of
// an associated type through a bound — a name, an associated name, an item — and
// `Nope` is not a type parameter of the function. It is not a module either, so the
// path names nothing and rustc refuses it with `E0433` ("cannot find type `Nope` in
// this scope"). A build that fell back to treating an unresolved first segment as a
// type parameter would compile this, so the case is what keeps the new dispatch
// keyed on a name the item's own parameter list declares.
//
// The function is called, because a generic body this build never instantiates is
// never checked — the refusal has to be reachable to be measured.
// ---
trait UInt: From<u8> {}

impl UInt for u32 {}

trait FloatTraits {
    type SigType: UInt;
}

struct F32 {
    bits: u32,
}

impl FloatTraits for F32 {
    type SigType = u32;
}

fn zero<Float: FloatTraits>(_value: Float) -> u32 {
    Nope::SigType::from(0)
}

fn main() {
    println!("{}", zero(F32 { bits: 1 }));
}
