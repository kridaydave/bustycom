// A vector whose element is a map: the element's own glue hands each table's block
// back where the vector gives the element up, and the block's entries go with it.
// This used to refuse (BUSTY002, "a vector of a type that owns a buffer"), because
// the release skipped the elements; it is supported now, so the case is a program
// whose output the differential test pins against rustc.
use std::collections::HashMap;

fn main() {
    let mut rows: Vec<HashMap<i64, i64>> = Vec::new();
    let mut a: HashMap<i64, i64> = HashMap::new();
    a.insert(1, 10);
    a.insert(2, 20);
    rows.push(a);
    let mut b: HashMap<i64, i64> = HashMap::new();
    b.insert(3, 30);
    rows.push(b);
    println!("{}", rows.len());
    rows.clear();
    println!("{}", rows.len());
    let mut one: Vec<HashMap<i64, i64>> = Vec::new();
    let mut m: HashMap<i64, i64> = HashMap::new();
    m.insert(9, 90);
    one.push(m);
    for table in one {
        println!("{}", table.len());
    }
    let mut i = 0;
    while i < 20000 {
        let mut v: Vec<HashMap<i64, i64>> = Vec::new();
        let mut table: HashMap<i64, i64> = HashMap::new();
        table.insert(i, 1);
        v.push(table);
        i += 1;
    }
    println!("{}", i);
}
