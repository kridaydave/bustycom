// kind = "refuse"
// code = "BUSTY002"
// stdout = "4\n"
// exit = 0
//
// Field access through a user `Deref`: rustc autoderefs `w.v` and finds the
// target's field. This build has no lowering for it, so the surface is refused by
// name — an `E0609` here would name a field rustc finds, and an `E####` on a valid
// program reads as an error rather than as busty declining the shape.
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
    println!("{}", w.v);
}
