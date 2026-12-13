// kind = "error"
// code = "E0277"
//
// A signature that names an instantiation is an obligation like a call: `Holder`
// requires `T: Sealed`, and `u64` implements nothing, so rustc refuses the
// declaration rather than the projection that cannot settle behind it.
// ---
trait Sealed {
    type Buffer;
}

impl Sealed for u8 {
    type Buffer = u64;
}

struct Holder<T: Sealed> {
    b: T::Buffer,
}

struct W {
    h: Holder<u64>,
}

fn take(h: Holder<u64>) -> u64 {
    h.b
}

fn main() {
    println!("ok");
}
