// kind = "pass"
// stdout = "0 None true\n"
// exit = 0
//
// `Vec::default()`, `Option::default()` and `String::default()` resolve through the
// `Default` handler keyed on the **type**, not a path table: the vector has capacity
// zero, the option is `None`, the string is empty. The emptiness is asserted, not
// just that the call compiles.
// ---
fn main() {
    let v: Vec<u8> = Vec::default();
    let o: Option<u8> = Option::default();
    let s: String = String::default();
    println!("{} {:?} {}", v.capacity(), o, s.is_empty());
}
