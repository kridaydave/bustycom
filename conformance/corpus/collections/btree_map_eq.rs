// kind = "pass"
// stdout = "true\nfalse\nfalse\nfalse\ntrue false\n"
// exit = 0
// ---
// `eq` on a `BTreeMap` with owned keys and values: the lengths must agree and
// every key of one table must be found in the other with an equal value, while
// the tables' insertion orders do not decide the answer and an empty table
// equals only another empty one.
use std::collections::BTreeMap;

fn main() {
    let mut a: BTreeMap<String, String> = BTreeMap::new();
    a.insert(String::from("b"), String::from("two"));
    a.insert(String::from("a"), String::from("one"));
    let mut b: BTreeMap<String, String> = BTreeMap::new();
    b.insert(String::from("a"), String::from("one"));
    b.insert(String::from("b"), String::from("two"));
    println!("{}", a.eq(&b));
    b.insert(String::from("a"), String::from("uno"));
    println!("{}", a.eq(&b));
    b.remove("a");
    println!("{}", a.eq(&b));
    b.insert(String::from("a"), String::from("one"));
    b.insert(String::from("c"), String::from("three"));
    println!("{}", a.eq(&b));
    let empty: BTreeMap<String, String> = BTreeMap::new();
    let also: BTreeMap<String, String> = BTreeMap::new();
    println!("{} {}", empty.eq(&also), empty.eq(&b));
}
