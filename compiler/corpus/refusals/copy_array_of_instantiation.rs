// The element of an array in a `Copy` impl's field is named by its template: the
// message reads `[W; 2]` rather than `[{struct}; 2]`. The argument the array's
// element was written with is not carried by the element type, which is why the
// name stops at the template.
struct W<T> {
    v: T,
}

struct S {
    f: [W<u8>; 2],
}

impl Clone for S {
    fn clone(&self) -> S {
        S { f: self.f }
    }
}

impl Copy for S {}

fn main() {
    let s = S { f: [W { v: 1u8 }, W { v: 2u8 }] };
    println!("{}", s.f[1].v);
}
