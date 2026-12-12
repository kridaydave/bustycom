// kind = "refuse"
// code = "BUSTY002"
// stdout = "7\n"
// exit = 0
//
// Two user `Deref` levels in a place expression: `**o` walks `O -> W -> M`, and
// rustc follows as many levels as the name needs. This build lowers one level, so
// the chain is refused by name — an `E0614` here would name a type that cannot be
// dereferenced, which is a different mistake from a level not lowered yet.
// ---
struct M {
    v: i64,
}

struct W {
    m: M,
}

struct O {
    w: W,
}

impl std::ops::Deref for W {
    type Target = M;

    fn deref(&self) -> &M {
        &self.m
    }
}

impl std::ops::Deref for O {
    type Target = W;

    fn deref(&self) -> &W {
        &self.w
    }
}

fn main() {
    let o = O { w: W { m: M { v: 7 } } };
    println!("{}", (**o).v);
}
