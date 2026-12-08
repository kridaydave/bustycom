// kind = "refuse"
// code = "BUSTY002"
// stdout = "4\n"
// exit = 0
//
// A place use of `*w` through a user `Deref`: rustc calls the impl and yields a
// place inside the target. Refused by name — the method-call path through the same
// impl is lowered, the place path is not.
// ---
struct M {
    v: i64,
}

struct W {
    m: M,
}

impl std::ops::Deref for W {
    type Target = M;

    fn deref(&self) -> &M {
        &self.m
    }
}

fn main() {
    let w = W { m: M { v: 4 } };
    let r = &*w;
    println!("{}", (*r).v);
}
