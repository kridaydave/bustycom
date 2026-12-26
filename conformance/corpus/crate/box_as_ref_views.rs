// kind = "pass"
// stdout = "41\nhey 2 2\n41 7\n"
// exit = 0
//
// `impl<T: ?Sized> AsRef<T> for Box<T>` beyond the boxed object itself: a sized
// pointee, the inline pairs `Box<str>` and `Box<[T]>` hold, and a box standing
// behind a reference. The views read the values the box owns, so the bytes are
// what pin each shape.
// ---
trait Say {
    fn say(&self) -> u32;
}

struct S {
    v: u32,
}

impl Say for S {
    fn say(&self) -> u32 {
        7
    }
}

fn get(b: &Box<S>) -> &S {
    b.as_ref()
}

fn get_dyn(b: &Box<dyn Say>) -> &dyn Say {
    b.as_ref()
}

fn main() {
    let b: Box<S> = Box::new(S { v: 41 });
    let r: &S = b.as_ref();
    println!("{}", r.v);
    let bs: Box<str> = Box::from("hey");
    let rs: &str = bs.as_ref();
    let bv: Box<[u8]> = Box::from(&[1u8, 2][..]);
    let rv: &[u8] = bv.as_ref();
    println!("{} {} {}", rs, rv.len(), rv[1]);
    let d: Box<dyn Say> = Box::new(S { v: 0 });
    println!("{} {}", get(&b).v, get_dyn(&d).say());
}
