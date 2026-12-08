// kind = "pass"
// stdout = "Bag { items: [Item { n: 1 }, Item { n: 2 }], tag: None, boxed: 3, dims: [4, 5] }\ntrue\nfalse\n"
// exit = 0
//
// The builtin derives over container fields: `Debug` prints a `Vec`'s brackets, an
// `Option`'s `Some`/`None`, a `Box`'s pointee and an array's elements; `Clone`
// gives the copy a buffer of its own; equality feels a vector's length and elements.
// ---
#[derive(Clone, Debug, PartialEq, Eq)]
struct Item {
    n: u64,
}

#[derive(Clone, Debug, PartialEq)]
struct Bag {
    items: Vec<Item>,
    tag: Option<u64>,
    boxed: Box<u64>,
    dims: [u64; 2],
}

fn main() {
    let mut a = Bag { items: Vec::new(), tag: None, boxed: Box::new(3), dims: [4, 5] };
    a.items.push(Item { n: 1 });
    a.items.push(Item { n: 2 });
    let b = a.clone();
    println!("{:?}", b);
    println!("{}", a == b);
    let mut c = a.clone();
    c.items.push(Item { n: 3 });
    println!("{}", a == c);
}
