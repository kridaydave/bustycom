// kind = "pass"
// stdout = "3\n4\n5\n10\n"
// exit = 0
//
// An associated constant a trait declares and an impl provides, read four ways:
// `Self::N` inside the impl, `Prim::N` through a primitive type, `I::N` under a
// generic bound, `<T as Trait>::N` in another impl's initialiser, and the same
// qualified form reading a bound's constant in a body.
// ---
trait Int {
    const M: usize;
    fn m() -> usize;
}

impl Int for u8 {
    const M: usize = 3;
    fn m() -> usize {
        Self::M
    }
}

impl Int for u32 {
    const M: usize = 8;
    fn m() -> usize {
        0
    }
}

impl Int for u16 {
    const M: usize = <u8 as Int>::M + 1;
    fn m() -> usize {
        u8::M + 1
    }
}

fn generic<I: Int>() -> usize {
    I::M + 1
}

fn via<I: Int>() -> usize {
    <I as Int>::M + 1
}

fn main() {
    println!("{}", u8::m());
    println!("{}", u16::M);
    println!("{}", generic::<u16>());
    println!("{}", via::<u32>() + 1);
}
