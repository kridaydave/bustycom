// kind = "pass"
// stdout = "2\ntrue false\ntrue\nfalse\n1\n0\n1\n2 true\n"
// exit = 0
//
// A set of text, which is a shape a `serde` impl actually holds. A `String`
// element is the table's key and the table owns its buffer: a duplicate insert
// gives the second buffer back rather than storing it, `remove` gives the removed
// element's back, `clear` gives every one back, and the drop gives back whatever
// is left. `&str` and `String` elements hash and compare by content, so a lookup
// written as a `&str` finds a `String` stored beside it — `contains("apple")` on a
// set of `String` is the borrowed spelling rustc's `Borrow<str>` bound admits.
//
// The block that drops a set with a key still in it is the end-of-scope arm; the
// report runs both arms under `valgrind`, where the failure mode to watch for is a
// `String` key that is never freed — a leak a printed number cannot show.
// ---
use std::collections::HashSet;

fn main() {
    let mut owned: HashSet<String> = HashSet::new();
    owned.insert(String::from("pear"));
    owned.insert(String::from("apple"));
    owned.insert(String::from("pear"));
    println!("{}", owned.len());
    println!("{} {}", owned.contains("apple"), owned.contains("fig"));
    println!("{}", owned.remove("apple"));
    println!("{}", owned.remove("apple"));
    println!("{}", owned.len());
    owned.clear();
    println!("{}", owned.len());
    {
        let mut live: HashSet<String> = HashSet::new();
        live.insert(String::from("kept"));
        live.insert(String::from("kept"));
        println!("{}", live.len());
    }
    let mut borrowed: HashSet<&str> = HashSet::new();
    borrowed.insert("zed");
    borrowed.insert("ann");
    borrowed.insert("ann");
    println!("{} {}", borrowed.len(), borrowed.contains("ann"));
}
