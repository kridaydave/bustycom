// The builtin derives over **container** fields: a `Vec<T>`, an `Option<T>`, a
// `Box<T>` and a `[T; N]` are walked element by element rather than copied as
// words, which is what rustc's expansions do. `Debug` prints rustc's brackets —
// `[1, 2]`, `Some(1)`, `None` — `Clone` gives the copy a buffer of its own,
// `==` feels a vector's length and its elements, `Ord` compares a vector
// lexicographically and puts `None` before every `Some`. `Hash` is derived for
// coverage only: its value is this build's FNV-1a sink, not rustc's.
//
// `Held` carries a `Box<Item>` and no `Debug`: this build prints a `Box`'s
// pointee only when reading it is a copy, so a struct behind a box is refused by
// name where a derive would have to print it (the refusal is in
// `refusals/derive_debug_box_of_struct.rs`). The other four traits walk it.

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Item {
    n: u64,
    big: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Bag {
    items: Vec<Item>,
    counts: Vec<u64>,
    first: Option<Item>,
    peak: Option<u64>,
    cursor: Box<u64>,
    pair: [Item; 2],
    dims: [u64; 3],
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Held {
    boxed: Box<Item>,
    note: Option<Item>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Nums {
    values: Vec<u64>,
}

fn empty_bag() -> Bag {
    Bag {
        items: Vec::new(),
        counts: Vec::new(),
        first: None,
        peak: None,
        cursor: Box::new(0),
        pair: [Item { n: 0, big: false }, Item { n: 1, big: false }],
        dims: [0, 0, 0],
    }
}

fn main() {
    let mut a = Bag {
        items: Vec::new(),
        counts: Vec::new(),
        first: Some(Item { n: 4, big: true }),
        peak: None,
        cursor: Box::new(6),
        pair: [Item { n: 7, big: true }, Item { n: 8, big: false }],
        dims: [9, 10, 11],
    };
    a.items.push(Item { n: 1, big: false });
    a.items.push(Item { n: 2, big: true });
    a.counts.push(2);
    a.counts.push(3);

    // `Debug`: the whole shape, with the containers printed the way rustc prints
    // them, and an empty one printed as empty brackets.
    println!("{:?}", a);
    println!("{:?}", empty_bag());

    // `Clone`: every element is cloned into a buffer of its own. Growing the clone
    // leaves the original where it was, which a copy of the vector's three words
    // would not.
    let mut b = a.clone();
    b.items.push(Item { n: 3, big: false });
    b.counts.push(4);
    println!("{} {} {} {}", a.items.len(), b.items.len(), a.counts.len(), b.counts.len());
    println!("{}", a == b);

    // `PartialEq`: the length of a vector, an element deep inside one, an array's
    // element, an `Option`'s tag and a `Box`'s pointee are each felt.
    let same = a.clone();
    println!("{}", a == same);
    let mut longer = a.clone();
    longer.counts.push(4);
    println!("{}", a == longer);
    let mut deep = a.clone();
    deep.items.pop();
    deep.items.push(Item { n: 2, big: false });
    println!("{}", a == deep);
    let mut tagged = a.clone();
    tagged.peak = Some(2);
    println!("{}", a == tagged);
    let mut boxed = a.clone();
    boxed.cursor = Box::new(7);
    println!("{}", a == boxed);
    let mut array = a.clone();
    array.pair[1] = Item { n: 9, big: false };
    println!("{}", a == array);

    // A `Box<Item>` is cloned through its pointee and compared through it too.
    let mut held = Held { boxed: Box::new(Item { n: 1, big: false }), note: None };
    let held_copy = held.clone();
    held.boxed = Box::new(Item { n: 2, big: false });
    println!("{} {} {}", held == held_copy, held > held_copy, held_copy < held);
    let mut noted = held_copy.clone();
    noted.note = Some(Item { n: 0, big: false });
    println!("{} {}", held_copy < noted, held_copy == noted);

    // `Ord`/`PartialOrd` over containers: a vector is lexicographic, an `Option`
    // puts `None` first, an array and a `Box` compare by their contents.
    let short = Nums { values: Vec::new() };
    let mut one = Nums { values: Vec::new() };
    one.values.push(1);
    let mut one_three = Nums { values: Vec::new() };
    one_three.values.push(1);
    one_three.values.push(3);
    let mut one_two = Nums { values: Vec::new() };
    one_two.values.push(1);
    one_two.values.push(2);
    println!("{} {} {}", short < one, one < one_two, one_two < one_three);
    println!("{} {} {}", one_two > one, one_two >= one_two, one_two <= one_three);

    let mut none = empty_bag();
    none.first = None;
    let mut some = empty_bag();
    some.first = Some(Item { n: 0, big: false });
    println!("{} {}", none < some, some > none);
    none.peak = None;
    some.peak = Some(0);
    println!("{} {}", none < some, none == some);
    let mut shifted = a.clone();
    shifted.dims = [9, 10, 12];
    println!("{} {}", a < shifted, shifted > a);
}
