// kind = "pass"
// stdout = "i32 1\ni64 4294967297\nu8 2\nbool true\n"
// exit = 0
//
// One generic call, four instantiations, four answers: `make` is `Option<Wrap<T>>`
// and each call settles its own `T`. The payload is what makes this worth pinning —
// an instantiation built from the argument *before* it settles is a second def of a
// template that already has one, and a compiler that re-used it would print the same
// answer at every type: `4294967297` truncated to an `i32` payload reads `1`, and a
// `bool` payload read at word width is not `true`. The sizes here are deliberately
// different (1, 4, 8) so a mis-sized instance changes the bytes rather than the code
// path, and the `i64` value carries a set high word so a 32-bit read is visible.
// ---
struct Wrap<T> {
    v: T,
}

fn make<T>(x: T) -> Option<Wrap<T>> {
    Some(Wrap { v: x })
}

fn main() {
    match make(1i32) {
        Some(w) => println!("i32 {}", w.v),
        None => println!("i32 none"),
    }
    match make(4294967297i64) {
        Some(w) => println!("i64 {}", w.v),
        None => println!("i64 none"),
    }
    match make(2u8) {
        Some(w) => println!("u8 {}", w.v),
        None => println!("u8 none"),
    }
    match make(true) {
        Some(w) => println!("bool {}", w.v),
        None => println!("bool none"),
    }
}
