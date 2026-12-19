// kind = "error"
// code = "E0747"
//
// A type written where the template declared a const parameter: `Arr<u8>` on
// `struct Arr<const N: usize>`, which is rustc's E0747 "type provided when a
// constant was expected". The two kinds of slot are not interchangeable, and the
// argument is read by the slot it lands in — a build that carried `u8` as a value
// would lay the struct out at a length `u8` never named.
// ---
struct Arr<const N: usize> {
    data: [u8; N],
}

fn main() {
    let a: Arr<u8> = Arr { data: [0] };
    println!("{}", a.data[0]);
}
