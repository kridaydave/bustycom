// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// The element is a struct with the parameter inside it — `Vec<Wrap<T>>` — and the
// argument list names no argument, so `T` comes from `Wrap<u8>`. This is the admit
// that keeps the walk honest: it has to look *inside* the instantiation's own
// arguments and still answer that the element is not open, because `Wrap<u8>` has
// replaced its parameter. It prints `2` on `64b1f398` as well, so the row pins the
// recursion against over-refusing rather than recording a shape this branch wins.
// ---
struct Wrap<T> {
    v: T,
}

fn take<T>(items: Vec<Wrap<T>>) -> usize {
    items.len()
}

fn main() {
    let v = vec![Wrap { v: 1u8 }, Wrap { v: 2u8 }];
    println!("{}", take(v));
}
