// kind = "pass"
// stdout = "0\n"
// exit = 0
//
// The same handle holding a `Vec<u8>`: no `String` anywhere, which is why a
// String-only predicate never saw the 640 bytes (480 direct, 160 indirect) in 20
// blocks this leaked while it was admitted. Master's `Mutex` release reaches the
// payload now, so the row is promoted to `pass` with rustc's bytes; the shape stays
// in the corpus because it is the one that said the question is "what does this value
// own", not "does it hold a `String`".
// ---
use std::collections::LinkedList;
use std::sync::Mutex;

struct Held {
    m: Mutex<Vec<u8>>,
    n: i64,
}

fn main() {
    let mut list: LinkedList<Held> = LinkedList::new();
    for i in 0..20 {
        let mut bytes: Vec<u8> = Vec::new();
        bytes.push(1);
        list.push_back(Held { m: Mutex::new(bytes), n: i });
    }
    list.clear();
    println!("{}", list.len());
}
