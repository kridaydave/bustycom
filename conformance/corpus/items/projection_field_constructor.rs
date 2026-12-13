// kind = "pass"
// stdout = "7 3\n"
// exit = 0
//
// The instantiation built inside a generic function rather than at the call: the
// projection is substituted where the parameter is, so the layout is the one the
// monomorphised body needs, not the open template's.
// ---
trait Sealed {
    type Buffer;
}

impl Sealed for u8 {
    type Buffer = u64;
}

impl Sealed for u32 {
    type Buffer = u8;
}

struct Holder<T: Sealed> {
    b: T::Buffer,
}

fn mk<T: Sealed>(b: T::Buffer) -> Holder<T> {
    Holder { b: b }
}

fn main() {
    let a = mk::<u8>(7u64);
    let b = mk::<u32>(3u8);
    println!("{} {}", a.b, b.b);
}
