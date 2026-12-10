// Refused by name. (rustc compiles this: `N` is a value inside the item that
// declares it, and `N - 1` is an index `usize` reaches.)
//
// A body reading a const parameter as a value: the length of the array is known
// at each instantiation, and this build reads a const parameter where a type's
// length is written, not inside a body.
struct Cell<T, const N: usize> {
    items: [u64; N],
    tag: T,
}

impl<T: Copy, const N: usize> Cell<T, N> {
    fn last(&self) -> u64 {
        self.items[N - 1]
    }
}

fn main() {
    let cell: Cell<u8, 3> = Cell { items: [4, 5, 6], tag: 1 };
    println!("{}", cell.last());
}
