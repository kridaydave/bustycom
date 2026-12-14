// kind = "pass"
// stdout = "6 4 4 4\n"
// exit = 0
//
// A lifetime-bearing `impl` whose parameter sits behind a reference: the four
// spellings that decide where the parameter is settled. `Wrap::new(5u32)` has no
// lifetime and settles `T` at the argument; `R3::new(&a)` is the shape that used
// to refuse — the call settles `T` from `&a` *after* the return type was named, so
// the receiver's type still held the open variable and a field declared `&'a T`
// was read as `&{generic}` (`E0614`). The turbofish settles the type before the
// call, and `R4`'s elided lifetime takes `&'static T`. All four print what rustc
// prints.
// ---
struct Wrap<T>(T);
impl<T> Wrap<T> {
    fn new(v: T) -> Self {
        Wrap(v)
    }
}

struct R3<'a, T>(&'a T);
impl<'a, T> R3<'a, T> {
    fn new(v: &'a T) -> Self {
        R3(v)
    }
}

struct R4<'a, T>(&'a T);
impl<T> R4<'_, T> {
    fn new(v: &'static T) -> Self {
        R4(v)
    }
}

static A: u32 = 3;

fn main() {
    let w = Wrap::new(5u32);
    let a = 3u32;
    let r = R3::new(&a);
    let r2 = R3::<u32>::new(&a);
    let r3 = R4::new(&A);
    println!("{} {} {} {}", w.0 + 1, *r.0 + 1, *r2.0 + 1, *r3.0 + 1);
}
