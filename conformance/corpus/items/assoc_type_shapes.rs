// kind = "pass"
// stdout = "42\n43\n"
// exit = 0
//
// `Self::Item` in the impl's signature and body, and the qualified spelling
// `<T as Producer>::Item` as a return type through a bounded function.
// ---
trait Producer {
    type Item;
    fn produce(&mut self) -> Self::Item;
}

struct Counter {
    n: i64,
}

impl Producer for Counter {
    type Item = i64;
    fn produce(&mut self) -> Self::Item {
        self.n = self.n + 1;
        let out: Self::Item = self.n;
        out
    }
}

fn first<T: Producer>(p: &mut T) -> <T as Producer>::Item {
    p.produce()
}

fn main() {
    let mut c = Counter { n: 41 };
    println!("{}", first(&mut c));
    println!("{}", c.produce());
}
