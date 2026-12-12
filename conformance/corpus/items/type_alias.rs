// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// A plain type alias names an existing type: a binding written at the alias name
// expands to the type it stands for, here `u8`, and prints the value it holds.
// ---
type T = u8;
fn main() {
    let v: T = 7;
    println!("{}", v);
}
