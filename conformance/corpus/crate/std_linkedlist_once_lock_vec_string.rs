// kind = "pass"
// stdout = "0\n"
// exit = 0
//
// A handle whose payload is a sequence of owned `String`s: `OnceLock<Vec<String>>` as
// an element, admitted and released with nothing left behind (`0 bytes in use at
// exit`, valgrind) on the merged tree that carries #513's `String` sequence element.
// It exists because BUST-271 measured that this shape compiled on master and refused
// on this branch before the merge — the predicate must admit an owner the release can
// give back, and "the payload has a `String` two containers down" is not the same
// question as "the value owns a `String` nothing frees".
// ---
use std::collections::LinkedList;
use std::sync::OnceLock;

fn main() {
    let mut list: LinkedList<OnceLock<Vec<String>>> = LinkedList::new();
    for i in 0..20 {
        let cell: OnceLock<Vec<String>> = OnceLock::new();
        let mut words: Vec<String> = Vec::new();
        words.push(String::from("abcd"));
        cell.set(words);
        list.push_back(cell);
    }
    list.clear();
    println!("{}", list.len());
}
