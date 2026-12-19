// `core::mem::take` is rustc's `replace(dest, T::default())`: the destination is
// refilled with the type's own `Default`, not with zeros. A struct whose default
// is not all-zero bytes is the shape that tells the two apart — the count is five
// in the value taken out and three in the place it came from — and a type that
// declares no `Default` at all is the missing bound rustc reports.
struct Counter {
    n: u64,
}

impl Default for Counter {
    fn default() -> Counter {
        Counter { n: 3 }
    }
}

fn main() {
    let mut counter = Counter { n: 5 };
    let was = core::mem::take(&mut counter);
    println!("{} {}", was.n, counter.n);
    let mut byte = 7u8;
    let first = std::mem::take(&mut byte);
    println!("{} {}", first, byte);
    let mut text = String::from("gone");
    let held = std::mem::take(&mut text);
    println!("{} {}", held, text.len());
}
