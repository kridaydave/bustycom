// kind = "pass"
// stdout = "10 98\n"
// exit = 0
//
// `String::into_bytes(self) -> Vec<u8>`: the string's three words — buffer,
// length, capacity — are the three words a `Vec<u8>` is, so the vector is those
// words moved out and the string's emptied header releases nothing. The length and
// the first byte are what rustc prints.
// ---
fn main() {
    let s = String::from("bytes here");
    let v: Vec<u8> = s.into_bytes();
    println!("{} {}", v.len(), v[0]);
}
