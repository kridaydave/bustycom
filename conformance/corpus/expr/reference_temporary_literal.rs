// kind = "pass"
// stdout = "true false\n"
// exit = 0
// ---
// A borrow of a literal against a borrow of a binding: both name `3`, so the
// pointees compare equal and the address test answers `false`. The second answer
// is the same shape one value apart, so a compiler that answered by address would
// have to be right about one of them by accident and cannot be right about both.
fn main() {
    let y: u8 = 3;
    let z: u8 = 4;
    println!("{} {}", &3u8 == &y, &3u8 == &z);
}
