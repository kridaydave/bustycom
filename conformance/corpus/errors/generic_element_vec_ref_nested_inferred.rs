// kind = "pass"
// stdout = "3\n"
// exit = 0
// ---
//
// The element has a parameter inside it and the position is a reference:
// `fn take<T>(items: &Vec<Wrap<T>>)` called with a `Vec<Wrap<u8>>`. Unifying the two
// pointees reaches the struct's own arguments, so `T` settles on `u8` two levels below
// the reference rather than at its surface.
struct Wrap<T> {
    v: T,
}

fn take<T>(items: &Vec<Wrap<T>>) -> usize {
    items.len()
}

fn main() {
    let v = vec![Wrap { v: 1u8 }, Wrap { v: 2u8 }, Wrap { v: 3u8 }];
    println!("{}", take(&v));
}
