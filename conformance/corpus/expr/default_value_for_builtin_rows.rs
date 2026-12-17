// kind = "pass"
// stdout = "0 0\n1 \"a\" true\n0\ntrue\ntrue\n0 0\n2 0\n0 0 0\n"
// exit = 0
//
// `Default::default()` where the expected type settles `Self` at a container, an
// owned string or a type a `derive` wrote an impl for. Rustc's `core` carries one
// `impl` per shape — `impl<T> Default for Vec<T>` answering `Vec::new()`,
// `impl<T> Default for Option<T>` answering `None`, `impl Default for String`
// answering `String::new()` — and this build's prelude carried only the scalars
// and the string, so `let v: Vec<T> = Default::default();` was `E0599` for a type
// rustc gives the empty vector.
//
// Each value is printed, then used: an empty `Vec` whose capacity is not zero, or
// a default that answered a shared or uninitialised buffer, shows in the second
// number of the first two lines. `unwrap_or_default` reads the same default, so
// it is checked on the same payload types — the two readings must agree about a
// payload's default or one of them is wrong.
//
// Still refused, and named here rather than implied: the type-path spelling
// (`Vec::default()`, `Option::default()`, `Option::<u8>::default()`), which the
// container-call table does not carry; `Box<u8>: Default`, which no row declares;
// and `W::default()` where `W` has type parameters, which reports `E0283` even
// when the expected type is written — the same call as `Default::default()` with
// that type settles and compiles.
// ---
#[derive(Default)]
struct Pair {
    left: i32,
    right: Vec<u8>,
}

#[derive(Default)]
struct Holder {
    count: usize,
    name: String,
    items: Vec<Vec<u8>>,
}

fn main() {
    let v: Vec<u8> = Default::default();
    println!("{} {}", v.len(), v.capacity());
    let mut w: Vec<String> = Default::default();
    w.push(String::from("a"));
    println!("{} {:?} {}", w.len(), w[0], w.capacity() > 0);
    let s: String = Default::default();
    println!("{}", s.len());
    let o: Option<u8> = Default::default();
    println!("{}", o.is_none());
    let e: Option<Vec<u8>> = Default::default();
    println!("{}", e.is_none());
    let d: Pair = Default::default();
    println!("{} {}", d.left, d.right.len());
    let filled: Option<Vec<u8>> = Some(vec![1, 2]);
    println!("{} {}", filled.unwrap_or_default().len(), e.unwrap_or_default().len());
    let wrapped: Holder = Default::default();
    println!("{} {} {:?}", wrapped.count, wrapped.name.len(), wrapped.items.len());
}
