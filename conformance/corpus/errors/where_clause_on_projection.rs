// kind = "error"
// code = "E0277"
//
// The negative half of a clause on a projection: `I::Item` is a promise about
// each instantiation, and the instantiation that passes `Loosy` — a type no impl
// of `Pair` names — breaks it. A clause accepted and never enforced would compile
// this program; rustc refuses it with the code the header names.
// ---
trait Pair {
    type Key;
    fn key(&self) -> Self::Key;
}

trait It {
    type Item;
    fn next(&mut self) -> Option<Self::Item>;
}

struct Loosy {
    v: i64,
}

struct Once {
    used: bool,
}

impl It for Once {
    type Item = Loosy;
    fn next(&mut self) -> Option<Loosy> {
        if self.used {
            return None;
        }
        self.used = true;
        Some(Loosy { v: 7 })
    }
}

struct MapDes<I>
where
    I: It,
    I::Item: Pair,
{
    iter: I,
}

fn main() {
    let m = MapDes { iter: Once { used: false } };
    let _ = m;
}
