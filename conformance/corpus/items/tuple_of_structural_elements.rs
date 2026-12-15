// kind = "pass"
// stdout = "3 5\n1 7 8\n0 7\n1 8\n2 9\n3 5\n"
// exit = 0
//
// A tuple element that is itself a pattern: `(i, &b)`, `(x, Some((y, z)))`. The
// element is read into its own local and the inner pattern is matched against it —
// the edge a variant's field already took — so a reference pattern, a nested option
// and a tuple inside a tuple all bind. Before this, any structural element was
// refused by name as "a nested pattern", which is why `for (i, &byte)` could not be
// reached by rewriting it as a `let` at the top of the loop body.
// ---
fn main() {
    let pair = (3usize, &5u8);
    let (i, &b) = pair;
    println!("{} {}", i, b);
    let nested = (1u8, Some((7u16, 8u16)));
    match nested {
        (x, Some((y, z))) => println!("{} {} {}", x, y, z),
        _ => println!("none"),
    }
    let arr = [7u8, 8, 9];
    let mut k = 0usize;
    while k < arr.len() {
        let (j, &v) = (k, &arr[k]);
        println!("{} {}", j, v);
        k += 1;
    }
    match pair {
        (i, &v) => println!("{} {}", i, v),
    }
}
