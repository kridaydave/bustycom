// kind = "pass"
// stdout = "1 2\n(11, 22)\n"
// exit = 0
//
// TLDR: a tuple pattern matches the tuple a reference points at, and under `&mut`
// each element is a `&mut` to the field the arm writes.
//
// A tuple pattern over `&p` reads `p` through before the elements are bound —
// rustc's default binding mode over a `&(i64, i64)`, which is a one-word reference
// to the tuple itself. This build refused both shapes with `E0308: expected
// `&{tuple}`, found a tuple pattern`, because its reference-shape list had no row
// for a value carried inline: the `&Option<T>` row is a pointee in the store and a
// `&(i64, i64)` is not. Under `&mut` the elements bind `&mut i64`, so a write
// through `*a` prints the tuple the arm changed rather than the `(1, 2)` a
// by-value binding would leave behind.
// ---
fn main() {
    let p = (1i64, 2i64);
    match &p {
        (a, b) => println!("{} {}", a, b),
    }

    let mut q = (1i64, 2i64);
    match &mut q {
        (a, b) => {
            *a += 10;
            *b += 20;
        }
    }
    println!("{:?}", q);
}
