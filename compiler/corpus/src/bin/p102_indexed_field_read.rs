// A field read of an element indexed out of a sequence — `g.items[0].args.len()`.
// rustc projects the index in place and reads the field out of the element's own
// storage; the element lives in the vector's allocation for as long as the vector
// does, so nothing is copied and nothing is released twice. This build reads the
// element where it lies: the index borrows it, and the field read walks that
// borrow.
//
// The neighbours a field read of an element has, all of them rustc's programs: a
// second read of the same field (the buffer is not emptied by the first), a field
// that is a copy rather than a buffer, an index of a `u8` field, the same shapes
// over an array, and the field read inside a formatting argument as a receiver
// (`.len()`) rather than as the value formatted, which is still refused by name.
struct Item {
    args: Vec<String>,
    n: i64,
}

struct G {
    items: Vec<Item>,
}

struct Bag {
    v: Vec<u8>,
}

fn args_len(g: &G) -> usize {
    g.items[0].args.len()
}

fn n(g: &G) -> i64 {
    g.items[0].n
}

fn main() {
    let g = G { items: vec![Item { args: vec!["ab".to_string(), "cde".to_string()], n: 7 }] };
    println!("{} {}", args_len(&g), args_len(&g));
    println!("{}", n(&g));
    println!("{} {}", g.items[0].args.len(), g.items[0].n);

    let mut v: Vec<Bag> = Vec::new();
    v.push(Bag { v: vec![1u8; 3] });
    println!("{} {}", v[0].v.len(), v[0].v[0]);
    println!("{}", v[0].v.len() + v[0].v[2] as usize);

    let a: [Bag; 1] = [Bag { v: vec![9u8; 2] }];
    println!("{} {}", a[0].v.len(), a[0].v[1]);
}
