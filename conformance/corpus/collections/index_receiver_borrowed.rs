// kind = "pass"
// stdout = "ab cde\n2 ab\nxy 2\np q\ncde 2\n"
// exit = 0
//
// `to_string`, `clone`, `len`, `as_str` and `as_bytes` all take `&self`, so an
// index receiver is borrowed where it sits: `words[0].to_string()` is rustc's
// `&words[0]`, and the element stays the sequence's. Every arm of the receiver
// walk that reads for a `&self` method has to ask the method's receiver kind —
// `to_string`'s probe pool read the receiver as a value, so it met the move walk
// and refused `E0507` on a program rustc compiles, and the borrow spelling landed
// on `as_str` with a value where a place was wanted.
//
// The element is never copied out of the sequence here, and the last line reads
// the element and its length again after four calls that took it: nothing moved.
// The move spelling is still `E0507` on a vector and `E0508` on an array, pinned
// by `expr/vec_index_move_error.rs` and `expr/array_index_move_error.rs` — the
// flag that decides it is the receiver kind, not the index.
// ---
fn main() {
    let words: Vec<String> = vec![String::from("ab"), String::from("cde")];
    println!("{} {}", words[0].to_string(), words[1].clone());
    println!("{} {}", words[0].len(), words[0].as_str());
    let boxed: Box<Vec<String>> = Box::new(vec![String::from("xy")]);
    println!("{} {}", (*boxed)[0].to_string(), words[0].as_bytes().len());
    let arr: [String; 2] = [String::from("p"), String::from("q")];
    println!("{} {}", arr[0].to_string(), arr[1].as_str());
    println!("{} {}", words[1], words[0].len());
}
