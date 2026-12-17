// kind = "error"
// code = "E0747"
//
// The other direction of `type_argument_at_a_const_slot`: a constant written where
// the template declared a type parameter, which is rustc's E0747 "constant
// provided when a type was expected".
// ---
struct Wrap<T> {
    value: T,
}

fn main() {
    let w: Wrap<3> = Wrap { value: 1u8 };
    println!("{}", w.value);
}
