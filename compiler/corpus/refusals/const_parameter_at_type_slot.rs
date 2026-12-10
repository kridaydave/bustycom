// Refused by name. (rustc compiles this: `N` is a const parameter and `first` is
// declared with `N`'s type, `usize`.)
//
// A const parameter read as a type: `items` is a real array over `N`, and `first`
// writes `N` in a position that asks for a type.
struct Held<const N: usize> {
    items: [u64; N],
    first: N,
}

fn main() {
    let held: Held<2> = Held { items: [1, 2], first: 0 };
    println!("{}", held.first);
}
