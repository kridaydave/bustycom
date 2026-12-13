// kind = "refuse"
// code = "BUSTY002"
// stdout = "0\n"
// exit = 0
//
// The payload behind the pointer is a `Vec<u8>`, not a `String`: the same refusal,
// from the same rule. A predicate that only asked "does this hold a `String`" admits
// this and leaks the vector's buffer — measured at 640 bytes (480 direct, 160
// indirect) in 20 blocks, with the list compiled and printing `0`. The shape is a
// struct field holding `Mutex<Vec<u8>>`, so the walk has to reach a pointer field
// through an `Adt` field to refuse it. The stdout is what rustc prints.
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
