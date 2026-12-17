// kind = "pass"
// stdout = "abcd cde!\n4 2\ncde! and a tail long enough that the buffer has to grow\np qq\n"
// exit = 0
//
// `push_str` and `push` take `&mut self`, so an index receiver is a write through
// the element where it sits: `words[0].push_str("cd")` is rustc's
// `IndexMut::index_mut(&mut words, 0)`, not a read of the element and a store
// back. The `&self` sibling (`words[0].to_string()`) is
// `index_receiver_borrowed`; this one refused `E0070 invalid left-hand side of an
// assignment` on a program rustc compiles, because the write's receiver reached
// the place walk, and an indexed element is not a place this build projects into
// — the index carries a bounds check a projection cannot.
//
// The element is written through its own address, bounds-checked as a read is, so
// nothing is copied out of the sequence and put back: a read-and-store would give
// one buffer two owners, and a `push_str` that grows the buffer would then free
// the allocation the slot still names. The growth past the original capacity is
// the line that would go wrong first, and `words[0].len()` after the append is the
// read that proves the bytes landed in the element the sequence holds.
// ---
fn add(w: &mut Vec<String>) {
    w[1].push('!');
}

fn main() {
    let mut words: Vec<String> = vec![String::from("ab"), String::from("cde")];
    words[0].push_str("cd");
    add(&mut words);
    println!("{} {}", words[0], words[1]);
    println!("{} {}", words[0].len(), words.len());
    words[1].push_str(" and a tail long enough that the buffer has to grow");
    println!("{}", words[1]);
    let mut arr: [String; 2] = [String::from("p"), String::from("q")];
    arr[1].push_str("q");
    println!("{} {}", arr[0], arr[1]);
}
