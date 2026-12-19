// kind = "pass"
// stdout = "[0x0]\n"
// exit = 0
//
// A pointer as a sequence element. The element printer had no arm for one, so
// its answer was `Err` and `println!("{:?}", vec![std::ptr::null::<u8>()])`
// — a program rustc accepts and prints — came back `BUSTY001`: the build saying
// it broke. An internal error is the one failure a build-green tree can still
// ship, so it is a corpus case and not only a fix. The address is rustc's
// `0x0`.
// ---
fn main() {
    let v = vec![std::ptr::null::<u8>()];
    println!("{:?}", v);
}
