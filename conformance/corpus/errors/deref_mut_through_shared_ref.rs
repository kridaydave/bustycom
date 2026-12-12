// kind = "error"
// code = "E0594"
//
// A `DerefMut` write through a shared receiver: assigning a `W` to `*w` where `w: &W` would
// have to overwrite a place behind a `&`, which rustc forbids with `E0594` ("cannot
// assign to `*w`, which is behind a `&` reference"). The same code here, so a build
// that silently writes a copy fails this case rather than passing it.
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

fn set(w: &W) {
    *w = W { m: M { v: 9 } };
}

fn main() {
    let w = W { m: M { v: 1 } };
    set(&w);
    println!("{}", w.m.v);
}
