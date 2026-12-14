// kind = "pass"
// stdout = "15\n10\n16\n"
// exit = 0
// ---
// A const argument written without braces in an expression turbofish:
// `Cell::<u8, 3>::filled(…)`. rustc reads a lone literal there as a const
// argument, and both front ends must agree that it is one — the fast body parser
// used to refuse the body at the `3` and hand it to `syn`, which parsed it a
// second time. Two instantiations of different lengths, so a body that ignored
// `N` and took the first instantiation's array would print the wrong total.
struct Cell<T, const N: usize> {
    item: T,
    slots: [u64; N],
}

impl<T: Copy, const N: usize> Cell<T, N> {
    fn filled(item: T, v: u64) -> Cell<T, N> {
        Cell { item, slots: [v; N] }
    }
    fn total(&self) -> u64 {
        let mut i = 0;
        let mut t = 0u64;
        while i < N {
            t += self.slots[i];
            i += 1;
        }
        t
    }
}

fn main() {
    let a = Cell::<u8, 3>::filled(7, 5);
    let b = Cell::<u8, 5>::filled(9, 2);
    println!("{}", a.total());
    println!("{}", b.total());
    println!("{}", a.item as u64 + b.item as u64);
}
