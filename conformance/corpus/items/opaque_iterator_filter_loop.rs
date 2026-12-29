// kind = "pass"
// stdout = "2\n3\n"
// exit = 0
// ---
//
// A generic impl method answers `impl Iterator<Item = &T>`, and a `for` loop
// consumes `.filter(..)` over that opaque return: the call mints the
// instantiation's opaque row so its body settles, and the loop walks the item.
struct FlatSet<T> {
    items: Vec<T>,
}

impl<T> FlatSet<T> {
    fn iter(&self) -> impl Iterator<Item = &T> {
        self.items.iter()
    }
}

fn main() {
    let s = FlatSet { items: vec![1, 2, 3] };
    for r in s.iter().filter(|r| **r > 1) {
        println!("{}", r);
    }
}
