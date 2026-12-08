// kind = "refuse"
// code = "BUSTY002"
// stdout = "4\n"
// exit = 0
//
// A write through a user `Deref`/`DerefMut`: rustc calls `deref_mut` and stores
// into the target. This build lowers the method-call path through the same impl
// and not the place path, so the write is refused by name — `E0614` would name a
// type that cannot be dereferenced, which is a different mistake.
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

impl std::ops::DerefMut for W {
    fn deref_mut(&mut self) -> &mut M {
        &mut self.m
    }
}

fn main() {
    let mut w = W { m: M { v: 1 } };
    *w = M { v: 4 };
    println!("{}", w.m.v);
}
