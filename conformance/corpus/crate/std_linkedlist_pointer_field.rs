// kind = "pass"
// stdout = "0\n"
// exit = 0
//
// `Mutex<T>` is a payload behind a raw `__ptr<T>` field (`pub struct Mutex<T> { p:
// __ptr<T> }`), and this row was written as a refusal when that payload leaked: 100
// elements measured 304 allocs / 104 frees, 2,400 direct plus 700 indirect bytes lost.
// Master's release now reaches the payload — measured at `f8513c66` and on this head,
// `0 bytes in use at exit` — so the row is promoted here with rustc's bytes, which is
// what an outgrown refusal gets instead of a quieter home.
// ---
use std::collections::LinkedList;
use std::sync::Mutex;

fn main() {
    let mut list: LinkedList<Mutex<String>> = LinkedList::new();
    for i in 0..100 {
        list.push_back(Mutex::new(String::from("abcd")));
    }
    list.clear();
    println!("{}", list.len());
}
