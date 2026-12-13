// kind = "pass"
// stdout = "5 3\n"
// exit = 0
//
// The condition is a module-level `const bool`, which is the shape `zmij` writes with
// an associated constant instead: the length is folded from the constant's value, not
// from the text of the condition. The second binding is a length written as a block,
// which is where an `else` branch lives (`else { 4 }`) and the same node either way.
// ---
const WIDE: bool = false;

fn main() {
    let a: [u8; if WIDE { 2 } else { 5 }] = [0; 5];
    let b: [u8; { 3 }] = [7; 3];
    println!("{} {}", a.len(), b.len());
}
