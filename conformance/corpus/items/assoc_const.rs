// kind = "pass"
// stdout = "7\n5\n"
// exit = 0
//
// An associated constant, read through `Self` inside the impl and through the
// type outside it.
// ---
struct Origin {
    n: i64,
}

impl Origin {
    const BASE: i64 = 5;

    fn score(&self) -> i64 {
        self.n + Self::BASE
    }
}

fn main() {
    let o = Origin { n: 2 };
    println!("{}", o.score());
    println!("{}", Origin::BASE);
}
