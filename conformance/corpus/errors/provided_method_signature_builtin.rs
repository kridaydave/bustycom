// kind = "error"
// code = "E0053"
//
// The same refusal on a trait this build materialises itself: `PartialEq::ne` is
// provided from `eq` and answers `bool`, so an override answering `u8` is rustc's
// E0053. The declared path is a user trait, the spliced path `Iterator`, and this
// one the synthesised row — the three the check covers.
// ---
struct Pair {
    a: i64,
    b: i64,
}

impl PartialEq for Pair {
    fn eq(&self, other: &Pair) -> bool {
        self.a == other.a && self.b == other.b
    }

    fn ne(&self, other: &Pair) -> u8 {
        let _ = other;
        0
    }
}

fn main() {
    let p = Pair { a: 1, b: 2 };
    println!("{}", p == Pair { a: 1, b: 2 });
}
