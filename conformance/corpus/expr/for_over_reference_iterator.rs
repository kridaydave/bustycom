// kind = "pass"
// stdout = "10\n0\n6\n"
// exit = 0
// ---
// `for x in &mut it` walks the iterator through the borrow: rustc's
// `impl<I: Iterator + ?Sized> Iterator for &mut I`, which is how proc-macro2
// reads a `&mut CharIndices` handed to a helper.
struct Count {
    at: u32,
    end: u32,
}

impl Count {
    fn new(end: u32) -> Count {
        Count { at: 0, end: end }
    }
}

impl Iterator for Count {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.at >= self.end {
            return None;
        }
        self.at += 1;
        Some(self.at)
    }
}

fn sum(rest: &mut Count) -> u32 {
    let mut total = 0;
    for n in rest {
        total += n;
    }
    total
}

fn main() {
    let mut counter = Count::new(4);
    println!("{}", sum(&mut counter));
    println!("{}", sum(&mut counter));
    println!("{}", sum(&mut Count::new(3)));
}
