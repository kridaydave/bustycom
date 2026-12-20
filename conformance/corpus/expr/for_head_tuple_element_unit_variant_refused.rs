// kind = "error"
// code = "E0005"
//
// The alias one level in: `for (N, k) in v.iter()` over pairs whose first
// element is `E`. The pair itself covers a tuple, but `N` covers one variant of
// its first element, so the head is refutable and rustc refuses it as `E0005`.
//
// The pair head is one of the shapes the loop binds itself rather than through
// the `match` binder, so it was the second way a variant alias could reach a
// local: this build compiled the loop and ran it.
// ---
enum E {
    A,
    B(u8),
}
use E::A as N;

fn main() {
    let v = vec![(E::A, 1i64), (E::B(2), 3)];
    for (N, k) in v.iter() {
        println!("{k}");
    }
}
