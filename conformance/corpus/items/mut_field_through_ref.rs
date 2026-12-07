// kind = "pass"
// stdout = "8\n"
// exit = 0
//
// A field written through a `&mut` to an instantiation: the dereference is one
// projection whether the pointee is still an application or the clone it names.
// ---
struct W<T> {
    v: T,
}

fn main() {
    let mut w: W<i64> = W { v: 4 };
    let m = &mut w;
    m.v = 8;
    println!("{}", w.v);
}
