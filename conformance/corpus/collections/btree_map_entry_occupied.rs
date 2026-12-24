// kind = "pass"
// stdout = "get one\nmutated one two\nstill one two\ninserted 41\ninto 42\n"
// exit = 0
// ---
// `OccupiedEntry::get`, `get_mut` and `into_mut` over a value that owns a
// buffer (an enum holding a `String`), with `or_insert` and
// `or_insert_with` offering an owning value the occupied arm must release.
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;

enum Val {
    Num(i64),
    Text(String),
}

fn main() {
    let mut m: BTreeMap<String, Val> = BTreeMap::new();
    m.insert(String::from("a"), Val::Text(String::from("one")));

    match m.entry(String::from("a")) {
        Entry::Occupied(o) => match o.get() {
            Val::Text(t) => println!("get {}", t),
            Val::Num(n) => println!("num {}", n),
        },
        Entry::Vacant(_) => println!("unexpected"),
    }

    match m.entry(String::from("a")) {
        Entry::Occupied(mut o) => {
            match o.get_mut() {
                Val::Text(t) => t.push_str(" two"),
                Val::Num(_) => {}
            }
            match o.get() {
                Val::Text(t) => println!("mutated {}", t),
                Val::Num(_) => println!("num"),
            }
        }
        Entry::Vacant(_) => println!("unexpected"),
    }

    let rejected = m.entry(String::from("a")).or_insert(Val::Text(String::from("discard")));
    match rejected {
        Val::Text(t) => println!("still {}", t),
        Val::Num(_) => println!("num"),
    }

    let fresh = m.entry(String::from("b")).or_insert_with(|| Val::Num(41));
    match fresh {
        Val::Num(n) => println!("inserted {}", n),
        Val::Text(_) => println!("text"),
    }

    let mut n: BTreeMap<String, i64> = BTreeMap::new();
    n.insert(String::from("k"), 41);
    match n.entry(String::from("k")) {
        Entry::Occupied(o) => {
            let v = o.into_mut();
            *v = *v + 1;
            println!("into {}", *v);
        }
        Entry::Vacant(_) => println!("unexpected"),
    }
}
