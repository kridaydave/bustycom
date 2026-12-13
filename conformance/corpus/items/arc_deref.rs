// kind = "pass"
// stdout = "7 3 4 2 false 2 hi\n"
// exit = 0
//
// `Deref` on a counted handle: `*a` on a `Copy` payload, a field reached through
// the handle, `len`/`is_empty` answered on the value the word holds, an index into
// an `Arc<Vec<u8>>` and a starred read of an `Arc<String>` — the shapes serde_core
// and proc-macro2 reach through `Rc` behind a deref. Each is the builtin word step
// the written `(*a).x` form already took; before this case only the written form
// was lowered, so every autoderef shape above was `E0609`, `E0599` or a refusal.
// ---
struct Point {
    x: i64,
    y: i64,
}

fn main() {
    let n = std::sync::Arc::new(7i64);
    let p = std::sync::Arc::new(Point { x: 3, y: 4 });
    let s = std::sync::Arc::new(String::from("hi"));
    let v = std::sync::Arc::new(vec![1u8, 2, 3]);
    println!("{} {} {} {} {} {} {}", *n, p.x, p.y, s.len(), s.is_empty(), v[1], *s);
}
