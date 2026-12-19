// `iter_mut()` as a *chain* value rather than a `for` head: rustc's item is
// `&mut T`, so a write through the item the chain hands reaches the sequence. This
// is the shape `clap_builder`'s `Command::get_subcommands_mut` has — a method
// answering `impl Iterator<Item = &mut Self>` over `self.subcommands.iter_mut()` —
// written here at every consumer that keeps an item: `for_each` writing through
// it, `find` answering `Option<&mut T>` whose payload is written, `next` on a
// walk bound to a name (which advances that name), a `count` that never touches
// the items, and a chain inside a helper whose `&mut Vec<T>` / `&mut [T]`
// parameter is what the writes reach. Each read below is of a value a write
// through the chain made, and it is printed after the chain has ended.
struct Counter {
    n: i64,
}

fn main() {
    // Written through a chain item, read back after the chain.
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    v.push(2);
    v.iter_mut().for_each(|x| *x = 7);
    println!("{} {}", v[0], v[1]);

    // A chain bound to a name, stepped: `next` advances the binding and the
    // address it answers is the element's own.
    let mut it = v.iter_mut();
    if let Some(first) = it.next() {
        *first = *first + 10;
    }
    if let Some(second) = it.next() {
        *second = *second + 20;
    }
    println!("{} {}", v[0], v[1]);

    // An element that is a struct, written a field at a time, and a `map` whose
    // closure reads through the item without writing it.
    let mut counters = vec![Counter { n: 1 }, Counter { n: 2 }];
    let total: i64 = counters.iter_mut().map(|c| c.n).sum();
    for c in counters.iter_mut() {
        c.n = c.n + total;
    }
    println!("{} {}", counters[0].n, counters[1].n);

    // `find` answers `Option<&mut T>`; the payload writes the sequence it was
    // found in, one field at a time.
    let found = counters.iter_mut().find(|c| c.n == 5);
    if let Some(hit) = found {
        hit.n = 30;
    }
    println!("{} {}", counters[0].n, counters[1].n);

    // A chain over a sequence in a helper: the `&mut` parameter is the buffer the
    // writes reach, through a `Vec` and through a `&mut [T]`.
    fn bump(xs: &mut Vec<i64>) {
        xs.iter_mut().for_each(|x| *x = *x * 2);
    }
    fn bump_slice(xs: &mut [i64]) {
        let mut walk = xs.iter_mut();
        if let Some(x) = walk.next() {
            *x = 0;
        }
    }
    let mut nums = vec![1i64, 2, 3];
    bump(&mut nums);
    bump_slice(&mut nums[1..]);
    println!("{} {} {}", nums[0], nums[1], nums[2]);

    // A consumer that never reads the item still walks the same source.
    println!("{} {}", nums.iter_mut().count(), nums.len());
}
