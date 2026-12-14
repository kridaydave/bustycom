// kind = "pass"
// stdout = "5 6\n7 8 9\n11\n1 2\n1\n"
// exit = 0
//
// `From<[T; N]> for (T, …, T)` — the tuple shape real code writes when it binds
// a two-element array back as a pair, and the one rustc declares with a single
// type parameter rather than N, so the elements must be one type repeated. A
// mixed tuple is `E0277` there and is not this conversion.
//
// The last two lines are the copy the conversion is: the array is read three
// times to build the tuple and is still usable afterwards, which a conversion
// written as a move out of the array would have made `E0382`.
//
// The refusal this used to be was the method: `no method named `into` found for
// [u8; 2]`, because the `Into` blanket was read only through a `From` impl and
// no such impl exists in this build's floor.
// ---
fn main() {
    let pair: (u8, u8) = [5u8, 6u8].into();
    println!("{} {}", pair.0, pair.1);

    let triple: (u16, u16, u16) = [7u16, 8u16, 9u16].into();
    println!("{} {} {}", triple.0, triple.1, triple.2);

    let wide: (u64, u64) = [10u64, 11u64].into();
    println!("{}", wide.1);

    let copy = [1i32, 2i32];
    let again: (i32, i32) = copy.into();
    println!("{} {}", again.0, again.1);
    println!("{}", copy[0]);
}
