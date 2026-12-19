// kind = "pass"
// stdout = "3\n"
// exit = 0
// ---
// The same read through `.iter().map(|s| s.object)`: the closure's parameter is
// `&Slot<E>` and the iterator's element settles it to `&Slot<i64>`. The reference's
// pointee def was the one shape the body's finalisation did not settle, so the field
// stayed the template's open `E` and codegen read it at the `i32` fallback width.
struct Slot<E> { object: E }
fn main() {
    let v = vec![Slot { object: 3i64 }];
    let mut total: i64 = 0;
    for n in v.iter().map(|s| s.object) {
        total = total + n;
    }
    println!("{}", total);
}
