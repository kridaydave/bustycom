// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// `str::rfind` answers a **byte** index, not a scalar index: `"héllo wörld"` has
// `é` as two bytes, so the last `o` is at byte 5, not scalar 4. The right answer is
// the same byte offset in rustc and in this build because both compare bytes.
// ---
fn main() {
    let s = "héllo wörld";
    match s.rfind('o') {
        Some(i) => println!("{}", i),
        None => println!("none"),
    }
}
