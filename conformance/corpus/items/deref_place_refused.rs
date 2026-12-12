// kind = "pass"
// stdout = "3\n8\n"
// exit = 0
//
// (The `_refused` in this file's name is historical: it was a `BUSTY002` refusal
// until this build learned the shape, and it is now a `pass` program. Renames are
// a master-side scoreboard decision, so the name stands.)
//
// A place through a user `Deref`/`DerefMut`: `&*w` is the reference the `deref`
// call hands back, `(*w).v` reads a field of its target, and `&mut *w` is the
// `deref_mut` call — the write lands in the wrapper's own field. rustc lowers each
// by calling the impl; this build does the same.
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
    let mut w = W { m: M { v: 3 } };
    let r = &*w;
    println!("{}", r.v);
    let m = &mut *w;
    m.v = 8;
    println!("{}", w.m.v);
}
