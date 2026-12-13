// kind = "refuse"
// code = "BUSTY002"
// stdout = "0\n"
// exit = 0
//
// The `String` here is behind a raw `__ptr<T>` field of a shipped type: the prelude
// declares `pub struct Mutex<T> { p: __ptr<T> }`, so the payload is one indirection
// deeper than a `Box` and invisible to anything that only walks fields as values.
// Measured before the fix, 100 elements: 304 allocs / 104 frees, 2,400 direct plus
// 700 indirect bytes lost, one block per element. Refused rather than answered —
// this build's release frees the pointer and never runs the payload's destructor.
// The stdout is what rustc prints for the day that release learns to.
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
