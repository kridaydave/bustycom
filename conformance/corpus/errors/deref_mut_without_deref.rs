// kind = "error"
// code = "E0277"
//
// `DerefMut` without `Deref`: rustc's "the trait bound `W: Deref` is not
// satisfied", and the same code here.
// ---
struct M {
    v: i64,
}

struct W {
    m: M,
}

impl std::ops::DerefMut for W {
    fn deref_mut(&mut self) -> &mut M {
        &mut self.m
    }
}

fn main() {
    let mut w = W { m: M { v: 1 } };
    println!("x");
}
