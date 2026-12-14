// kind = "pass"
// stdout = "3 10 0\n1 7\n0 true\n"
// exit = 0
// ---
// `mem::take` on a `&mut Vec<u8>` and a `&mut Vec<i32>`. A `Vec` is the same
// three words a `String` is and all-zero is an empty one, so the taken vector
// keeps its buffer and the destination is a real empty: `push` after the take
// grows it from the null buffer the way it grows any empty `Vec` (the third line
// is the length it reaches, not the capacity it was given). The empty `i32` vector
// checks the element type does not matter to the zeroed destination.
use std::mem;

fn main() {
    let mut v: Vec<u8> = vec![10, 20, 30];
    let taken = mem::take(&mut v);
    println!("{} {} {}", taken.len(), taken[0], v.len());
    v.push(7);
    println!("{} {}", v.len(), v[0]);
    let mut w: Vec<i32> = Vec::new();
    let empty = mem::take(&mut w);
    println!("{} {}", empty.len(), w.is_empty());
}
