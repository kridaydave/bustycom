// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// The bound is in argument position (`impl Fn(..)`) on a method of an impl whose
// where-clause names the impl's own generics: `V: Vector` and
// `<V as Vector>::Eq: CmpEq` are in scope at the bound, and the closure written at
// the call is checked against the signature the bound writes.
//
// memchr 2.8.4's `search_chunk` is this shape — `impl Fn(..)` on a method of
// `impl<V: Vector> One<V>` under a where-clause, with a closure written in place at
// the call inside `rfind_raw`. Its bound's parameter is a projection
// (`<<V as Vector>::Eq as CmpEq>::Mask`), which is a wall of its own; the bound here
// names `u32` so the case isolates the closure's signature rather than the
// projection.
// ---
trait Vector {
    type Eq;
}

trait CmpEq {
    fn same(&self, other: &Self) -> bool;
}

struct Bytes;

impl Vector for Bytes {
    type Eq = u32;
}

impl CmpEq for u32 {
    fn same(&self, other: &u32) -> bool {
        self == other
    }
}

struct Two<V: Vector>
where
    <V as Vector>::Eq: CmpEq,
{
    v: V,
}

impl<V: Vector> Two<V>
where
    <V as Vector>::Eq: CmpEq,
{
    fn search_chunk(&self, to_offset: impl Fn(u32) -> usize) -> usize {
        let mask: u32 = 7;
        to_offset(mask)
    }

    fn rfind_raw(&self) -> usize {
        self.search_chunk(|mask| mask as usize)
    }
}

fn main() {
    let two: Two<Bytes> = Two { v: Bytes };
    println!("{}", two.rfind_raw());
}
