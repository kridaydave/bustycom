// kind = "refuse"
// code = "BUSTY002"
// stdout = "0\n"
// exit = 0
//
// `OnceLock<T>` is the same shape as `Mutex<T>` — a `__ptr<T>` field behind a struct —
// and it is the one whose release does not reach the payload: with a set payload it
// loses **560 bytes (480 direct, 80 indirect) in 20 blocks**, measured on this head.
// So the pointer arm of the element predicate still has a live row: a handle is
// admitted when *its own* release reaches the payload (`Arc`, `Rc`, `Mutex`) and
// refused when it does not. The stdout is what rustc prints for the day that release
// learns to.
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
