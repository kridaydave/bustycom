// kind = "pass"
// stdout = "true\ntrue\ntrue\ntrue\n"
// exit = 0
//
// An `impl PartialOrd` that writes rustc's required method and nothing else:
// `fn partial_cmp(&self, other: &Self) -> Option<Ordering>`. rustc *provides*
// `lt`/`le`/`gt`/`ge` from it, so this is the shape every hand-written impl in a
// real crate has, and an impl missing nothing must not be E0046. `Loose` answers
// `None` for a pair it cannot order, so the `Option` the trait exists to return
// is not assumed `Some`.
// ---
use std::cmp::Ordering;

struct Id {
    n: i64,
}

impl PartialEq for Id {
    fn eq(&self, other: &Self) -> bool {
        self.n == other.n
    }
}

impl PartialOrd for Id {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        if self.n == other.n {
            Some(Ordering::Equal)
        } else if self.n < other.n {
            Some(Ordering::Less)
        } else {
            Some(Ordering::Greater)
        }
    }
}

struct Loose {
    n: i64,
}

impl PartialEq for Loose {
    fn eq(&self, other: &Self) -> bool {
        self.n == other.n
    }
}

impl PartialOrd for Loose {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        if self.n == other.n {
            Some(Ordering::Equal)
        } else {
            None
        }
    }
}

fn main() {
    let a = Id { n: 1 };
    let b = Id { n: 2 };
    println!("{}", a.partial_cmp(&b).is_some());
    println!("{}", a.partial_cmp(&a).is_some());

    let x = Loose { n: 5 };
    let y = Loose { n: 6 };
    let z = Loose { n: 5 };
    println!("{}", x.partial_cmp(&y).is_none());
    println!("{}", x.partial_cmp(&z).is_some());
}
