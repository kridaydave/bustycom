// kind = "pass"
// stdout = "3\n"
// exit = 0
// ---
// A generic struct's field read through a borrowed loop element must settle at the
// call site: `s` is `&Slot<i64>` and `object` is `i64`. Left at the template's open
// parameter, the field spilled at the `i32` fallback width, so the low half of the
// accumulator answered the value and the top half kept whatever the slot held —
// `3` for rustc, a stack-shaped number for this build.
struct Slot<E> { object: E }
fn main() {
    let v = vec![Slot { object: 3i64 }];
    let mut total: i64 = 0;
    for s in &v {
        total = total + s.object;
    }
    println!("{}", total);
}
