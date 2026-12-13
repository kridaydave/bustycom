// kind = "pass"
// stdout = "2\n"
// exit = 0
// ---
//
// The parameter is in the tuple's second slot and the two members have different types,
// `(u8, u16)` against a declared `(u8, T)`. A rule that answered from the first member
// alone would settle `T` on `u8` and refuse or mislay this; the members are unified one
// by one, so the second one settles on `u16` and the length still reads `2`.
fn take<T>(v: Vec<(u8, T)>) -> usize {
    v.len()
}

fn main() {
    let v = vec![(1u8, 9u16), (2u8, 8u16)];
    println!("{}", take(v));
}
