// kind = "error"
// code = "E0023"
//
// A tuple struct's pattern must name every field it takes: one element against a
// two-field tuple struct is rustc's `E0023`, and the message names the struct.
// ---
struct Pair(u8, u8);

fn main() {
    let p = Pair(1, 2);
    let Pair(a) = p;
    println!("{}", a);
}
