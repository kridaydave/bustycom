struct Bag<T> {
    items: Vec<T>,
}

fn main() {
    let b: Bag<u64> = Bag { items: Vec::new() };
    println!("{}", b.items.len());
}
