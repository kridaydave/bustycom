// Refused with rustc's code. (`Buf<3>` is a constant argument written where
// `Buf`'s single parameter is a type, and rustc refuses it as E0747, "constant
// provided when a type was expected".)
//
// A constant written where a type argument goes: the value and the type are not
// interchangeable arguments, and this build reads the slot rather than the
// spelling, so it says which slot the constant landed in.
struct Buf<T> {
    value: T,
}

fn main() {
    let buf: Buf<3> = Buf { value: 1 };
    println!("{}", buf.value);
}
