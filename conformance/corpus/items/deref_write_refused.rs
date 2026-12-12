// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// (The `_refused` in this file's name is historical: it was a `BUSTY002` refusal
// until this build learned the shape, and it is now a `pass` program. Renames are
// a master-side scoreboard decision, so the name stands.)
//
// A write through a user `DerefMut`: starring `w` and storing an `M { v: 4 }` calls
// `deref_mut` and stores into the target the wrapper owns. The program reads the
// wrapper's own field back, so a build that stores into a *copy* the read made — a
// value, not the place — prints the old `1`; the `4` here is the store landing
// where rustc puts it.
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
