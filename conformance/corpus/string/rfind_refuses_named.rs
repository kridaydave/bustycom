// kind = "refuse"
// stdout = "true\n"
// exit = 0
// code = "BUSTY002"
//
// `str::rfind` is a real std method (`serde_json`'s `error.rs:511` calls it) this
// build does not implement. It is refused as a gap, not as `E0599` "no method
// named", so a reader is not sent looking for a typo.
// ---
fn main() {
    let s = String::from("aXb");
    println!("{}", s.rfind('X').is_some());
}
