// A struct parameterised by a value: `Cell<T, const N: usize>` declared over
// `[u64; N]`, its impl header written `Cell<T, N>`, three instantiations at three
// widths, and one of them reached through another const parameter
// (`Pair<const N>` holding `Cell<u8, N>` beside `Cell<u8, 2>`).
//
// The length is a number only at the instantiation: `[u64; N]` in the declaration
// is an array whose length the application supplies, and every field type, method
// signature and body below is read at a width the call names.
struct Cell<T, const N: usize> {
    items: [u64; N],
    tag: T,
}

struct Pair<const N: usize> {
    head: Cell<u8, N>,
    tail: Cell<u8, 2>,
}

impl<T: Copy, const N: usize> Cell<T, N> {
    fn at(&self, i: usize) -> u64 {
        self.items[i]
    }

    fn tag_of(&self) -> T {
        self.tag
    }
}

struct Mark {
    index: u8,
}

impl Mark {
    fn weight(&self) -> u64 {
        self.index as u64
    }
}

fn main() {
    let three: Cell<u8, 3> = Cell { items: [10, 20, 30], tag: 1 };
    let five: Cell<u8, 5> = Cell { items: [1, 2, 3, 4, 5], tag: 2 };
    println!("{} {} {}", three.at(0), five.at(4), three.tag as u64 + five.tag as u64);

    let pair: Pair<4> = Pair {
        head: Cell { items: [7, 8, 9, 10], tag: 3 },
        tail: Cell { items: [11, 12], tag: 4 },
    };
    println!("{} {}", pair.head.at(3) + pair.head.tag as u64, pair.tail.at(1));

    let mark = Mark { index: 5 };
    println!("{}", mark.weight());
}
