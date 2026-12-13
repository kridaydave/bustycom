// kind = "pass"
// stdout = "6 3 3\n"
// exit = 0
//
// A type parameter written inside an element — `Vec<T>`, `&[T]`, `[T; N]` — is
// the generic *slice receiver* the crew named: `fn first<T>(s: &[T])` is legal
// Rust whose `T` arrives from the call. The element substitutes like any other
// parameter position once the argument list is explicit; before this row the
// call was `E0308` against `&[{type parameter}]`, a type the program never wrote.
// ---
fn first<T>(s: &[T]) -> usize {
    s.len()
}

fn take<T>(v: Vec<T>) -> usize {
    v.len()
}

fn span<T>(a: [T; 3]) -> usize {
    a.len()
}

fn main() {
    let v = vec![1u8, 2, 3];
    let a = [4u8, 5, 6];
    println!("{} {} {}", first::<u8>(&v) + first::<u8>(&a), take::<u8>(v), span::<u8>([7u8, 8, 9]));
}
