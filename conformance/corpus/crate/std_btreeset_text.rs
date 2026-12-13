// kind = "pass"
// stdout = "apple fig pear 3\ntrue false\ntrue\nfig pear \n0\nann zed 2\n"
// exit = 0
//
// A set of text, which is the shape a `serde` impl actually holds. `String`
// elements order by content and not by their three words, so the iteration
// order here is the only one rustc gives; a duplicate insert changes neither the
// length nor the order, `contains` and `remove` take the borrowed spelling
// (`&str` against a `String` element), and `clear` empties the table. The
// `&str` half pins that a borrowed element orders by content the same way.
//
// What a printed value cannot show is the ownership the table carries: a
// `String` key's buffer belongs to the table, so the destructor — and `remove`,
// and a `clear`, and an insert that finds the key already there — gives each one
// back. That is why the model admits an owning element at all rather than
// refusing it, and it is checked under `valgrind` in the report rather than by a
// line of stdout.
// ---
use std::collections::BTreeSet;

fn main() {
    let mut owned: BTreeSet<String> = BTreeSet::new();
    owned.insert(String::from("pear"));
    owned.insert(String::from("apple"));
    owned.insert(String::from("fig"));
    owned.insert(String::from("apple"));
    for w in &owned {
        print!("{w} ");
    }
    println!("{}", owned.len());
    println!("{} {}", owned.contains("fig"), owned.contains("kiwi"));
    println!("{}", owned.remove("apple"));
    for w in owned.iter() {
        print!("{w} ");
    }
    println!("");
    owned.clear();
    println!("{}", owned.len());
    let mut borrowed: BTreeSet<&str> = BTreeSet::new();
    borrowed.insert("zed");
    borrowed.insert("ann");
    borrowed.insert("ann");
    for w in &borrowed {
        print!("{w} ");
    }
    println!("{}", borrowed.len());
}
