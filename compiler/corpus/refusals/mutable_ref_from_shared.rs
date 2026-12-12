// The same pair one level up: a `&mut` return whose only source is a `&self`
// receiver. `&self` reborrows as a shared reference and never as a mutable one, so
// this is refused at registration by name rather than accepted and compiled into a
// write through a shared reference.
struct S<T> {
    v: T,
}

impl<T> S<T> {
    fn hand_out(&self) -> &mut T {
        loop {}
    }
}

fn main() {
    let s = S { v: 5i32 };
    let r = s.hand_out();
    *r = 6;
    println!("{}", s.v);
}
