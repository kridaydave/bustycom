// A vector whose element holds a buffer of its own: the element's own glue gives
// that buffer back where the vector gives the element up — the live length on
// `clear`, each element a by-value `for` takes, and the tail it never reaches.
// This used to refuse (BUSTY002, "a vector of a type that owns a buffer"), because
// the release freed the buffer and left every element in it alive; it is supported
// now, so the case is a program whose output the differential test pins against
// rustc.
struct Inner {
    v: Vec<i64>,
    tag: u8,
}

fn main() {
    let mut outer: Vec<Inner> = Vec::new();
    outer.push(Inner { v: vec![1, 2], tag: 1 });
    outer.push(Inner { v: vec![3], tag: 2 });
    println!("{}", outer.len());
    outer.clear();
    println!("{}", outer.len());
    let mut kept: Vec<Inner> = Vec::new();
    kept.push(Inner { v: vec![4, 5], tag: 3 });
    let mut total = 0;
    for item in kept {
        total = total + item.v.len() as i64;
        println!("{}", item.tag);
    }
    println!("{}", total);
    let mut i = 0;
    while i < 20000 {
        let mut o: Vec<Inner> = Vec::new();
        let mut x: Vec<i64> = Vec::new();
        x.push(i);
        o.push(Inner { v: x, tag: 0 });
        i += 1;
    }
    println!("{}", i);
}
