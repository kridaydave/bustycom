// kind = "pass"
// stdout = "0\n"
// exit = 0
//
// `OnceLock<T>` is a `__ptr<T>` field like `Mutex<T>`, and it was the last handle
// whose release did not reach its payload: with a set payload this row measured 560
// bytes (480 direct, 80 indirect) lost in 20 blocks, and master `1ede64bd` releases it
// — `0 bytes in use at exit` on master's own compiler and on this head. So the row is
// promoted with rustc's bytes. Kept as a `pass` rather than deleted because it is the
// spelling that says a handle's release is a measurement, not an assumption: `Mutex`
// and `OnceLock` each leaked here before their release learned to reach the payload.
// ---
use std::collections::LinkedList;
use std::sync::OnceLock;

fn main() {
    let mut list: LinkedList<OnceLock<String>> = LinkedList::new();
    for i in 0..20 {
        let cell: OnceLock<String> = OnceLock::new();
        cell.set(String::from("abcd"));
        list.push_back(cell);
    }
    list.clear();
    println!("{}", list.len());
}
