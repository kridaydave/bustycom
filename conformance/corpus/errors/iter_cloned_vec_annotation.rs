// kind = "error"
// code = "E0308"
//
// `cloned` is the adapter that takes the value out of `iter()`'s `&T` item, and the
// chain above it is still an iterator: `a.iter().cloned()` answers
// `Cloned<Iter<'_, i64>>`, so `let v: Vec<i64> = a.iter().cloned();` is rustc's
// E0308. The element is an integer on purpose — a `String` item is refused by name
// before this is reached, because this build copies the value out of the slot.
// ---
fn main() {
    let a = [1i64, 2];
    let v: Vec<i64> = a.iter().cloned();
    println!("{}", v.len());
}
