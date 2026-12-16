// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// Field access through a user `Deref`: rustc autoderefs `w.v` and finds the
// target's field, and this build walks the chain the same way — one `deref` call
// per level, and the field read inside the reference the last call hands back.
// The case was a refusal (`BUSTY002`) while no lowering existed; the shape it
// named is now the one lowered, so its expectation moved with it.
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
