// The shapes beside `generic_element_field_read` that already answered correctly: they
// are here so a fix to the generic field read cannot over-correct into them. rustc
// prints `3 1 9 5 4`: the generic element by index, the element count, a non-generic
// field of the same generic struct, a non-generic struct's field through a loop, and a
// generic struct's `String` field walked with `.len()`.
struct Slot<E> {
    tag: usize,
    object: E,
}

struct Plain {
    object: i64,
}

fn main() {
    let v = vec![Slot { tag: 9usize, object: 3i64 }];
    println!("{}", v[0].object);
    println!("{}", v.iter().map(|s| s.object).count());
    println!("{}", v[0].tag);

    let plain = vec![Plain { object: 5i64 }];
    let mut total = 0i64;
    for s in &plain {
        total = total + s.object;
    }
    println!("{}", total);

    let words = vec![Slot { tag: 1usize, object: String::from("ab") }, Slot { tag: 2usize, object: String::from("cd") }];
    let mut width = 0usize;
    for s in words.iter().map(|s| s.object.len()) {
        width = width + s;
    }
    println!("{}", width);
}
