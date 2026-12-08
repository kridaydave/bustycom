// kind = "pass"
// stdout = ""
// exit = 101
//
// A capacity no allocation can represent: `std` bounds a vector by `isize::MAX`
// bytes and panics `capacity overflow`, exit 101. Without the check the byte count
// wraps and the vector is handed a capacity it does not have.
// ---
fn main() {
    let v: Vec<i64> = Vec::with_capacity(1152921504606846976);
    println!("{}", v.capacity());
}
