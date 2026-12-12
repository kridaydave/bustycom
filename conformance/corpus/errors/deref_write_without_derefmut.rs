// kind = "error"
// code = "E0594"
//
// A starred write on a wrapper with `Deref` but no `DerefMut`: the star yields a shared
// place and the write cannot borrow it mutably, which rustc forbids with `E0594`
// ("cannot assign to data in dereference of `W`"). The same code here rather than a
// `BUSTY002`, so the shape reads as the error it is.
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
    let mut w = W { m: M { v: 1 } };
    *w = M { v: 4 };
    println!("{}", w.m.v);
}
