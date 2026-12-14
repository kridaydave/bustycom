// kind = "pass"
// stdout = "5 5\n3 3\n"
// exit = 0
//
// A `Copy` bound on an impl decides whether an instantiation is copied or moved.
// `impl<T: Copy> Copy for Pair<T>` reaches `Pair<u32>` and not `Pair<String>`, and
// a `#[derive(Copy, Clone)]` over a generic field is the same impl — so reading a
// value twice is legal in both. The instantiation is the one the literal's
// arguments name: written without an annotation the struct literal leaves the row
// open, and the copy has to be decided against the type inference settled rather
// than against the open row.
// ---
struct Pair<T> {
    left: T,
}

impl<T: Copy> Copy for Pair<T> {}

impl<T: Copy> Clone for Pair<T> {
    fn clone(&self) -> Self {
        *self
    }
}

#[derive(Copy, Clone)]
struct Wrap<T> {
    value: T,
}

fn main() {
    let a = Pair { left: 5u32 };
    let b = a;
    println!("{} {}", a.left, b.left);
    let c = Wrap { value: 3u8 };
    let d = c;
    println!("{} {}", c.value, d.value);
}
