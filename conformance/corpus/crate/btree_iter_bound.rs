// kind = "pass"
// stdout = "iter a 1\niter b 2\niter c 3\nparam a 1\nparam b 2\nparam c 3\n6\n"
// exit = 0
//
// `map.iter()` answers the borrow of the table, so a program can bind it as a local
// and then walk that local, and a `&BTreeMap` parameter is the same iterable. Both are rustc's shape: the iteration order is the table's, the
// pairs are borrowed views of the keys and values rather than copies, and the total
// crossed out of the walk is the sum of the borrowed values.
//
// Before this, `iter()` answered the table's block while its type said `&BTreeMap`,
// so a bound iterable and a `&BTreeMap` parameter were two different values under one
// type: the loop over the first was refused, and answering it with the block instead
// would have read a table that was not there. The borrow is what makes one type one
// representation.
// ---
use std::collections::BTreeMap;

fn walk(map: &BTreeMap<String, i64>) -> i64 {
    let mut total = 0;
    for (key, value) in map {
        println!("param {} {}", key, value);
        total = total + *value;
    }
    total
}

fn main() {
    let mut map: BTreeMap<String, i64> = BTreeMap::new();
    map.insert("b".to_string(), 2);
    map.insert("a".to_string(), 1);
    map.insert("c".to_string(), 3);

    let it = map.iter();
    for (key, value) in it {
        println!("iter {} {}", key, value);
    }

    println!("{}", walk(&map));
}
