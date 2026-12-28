// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `Option::map` produces an `Option<Box<T>>` payload
// ---
struct E {
    n: u8,
}

fn into_box(e: E) -> Box<E> {
    Box::new(e)
}

fn main() {
    let o: Option<E> = Some(E { n: 7 });
    let b: Option<Box<E>> = o.map(into_box);
    println!("{}", b.unwrap().n);
}
