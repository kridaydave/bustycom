// A const parameter read as a value: `[value; N]` as a repeat's count, `while i <
// N` as a bound, `N as u64` as an operand and `N - 1` as an index — all inside one
// function, checked at two widths.
//
// The two instantiations answer differently (`24` and `25`), which is what
// separates a const parameter from a constant substituted at one width: the body
// is checked per instantiation, and the value it reads is that instantiation's.
struct Cell<T, const N: usize> {
    items: [u64; N],
    tag: T,
}

impl<T: Copy, const N: usize> Cell<T, N> {
    fn filled(tag: T, value: u64) -> Self {
        Cell { items: [value; N], tag }
    }

    fn total(&self) -> u64 {
        let mut sum = 0;
        let mut i = 0;
        while i < N {
            sum += self.items[i];
            i += 1;
        }
        sum + N as u64
    }

    fn last_index(&self) -> usize {
        N - 1
    }
}

fn main() {
    let three: Cell<u8, 3> = Cell::filled(1, 7);
    let five: Cell<u8, 5> = Cell::filled(2, 4);
    println!("{} {} {} {}", three.total(), five.total(), three.last_index(), five.last_index());
}
