// kind = "error"
// code = "E0107"
//
// A struct whose only parameter is a const parameter, named with no argument list:
// rustc's E0107 "missing generics for struct `Arr`". The parameter has no default,
// so the short spelling names no type.
// ---
struct Arr<const N: usize> {
    data: [u8; N],
}

fn main() {
    let a: Arr = Arr { data: [0] };
    println!("{}", a.data[0]);
}
