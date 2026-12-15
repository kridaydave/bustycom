// kind = "pass"
// stdout = "3 4000000 4000000000\n3 4000000 4000000000\n"
// exit = 0
//
// One lifetime-bearing generic at three instantiations in a single program, each
// printing its own value: this is the case that would catch a *silent* confusion
// rather than a refusal. A field's parameter index that lands one off unifies two
// instantiations into one layout — `Seen<u8>` and `Seen<u64>` would then share the
// argument the other was built with and print each other's numbers — where every
// other case here can only see the refusal `&{generic}`. `first` reads the field
// through a value-typed return as well, so a swap inside the impl's own body is
// caught too.
// ---
struct Seen<'a, T>(&'a T);
impl<'a, T> Seen<'a, T> {
    fn new(v: &'a T) -> Self {
        Seen(v)
    }
    fn first(&self) -> T
    where
        T: Copy,
    {
        *self.0
    }
}

fn main() {
    let small: u8 = 3;
    let large: u32 = 4_000_000;
    let wide: u64 = 4_000_000_000;
    let s = Seen::new(&small);
    let l = Seen::new(&large);
    let w = Seen::new(&wide);
    println!("{} {} {}", *s.0, *l.0, *w.0);
    println!("{} {} {}", s.first(), l.first(), w.first());
}
