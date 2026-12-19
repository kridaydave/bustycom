// The name rustc gives a mutable slice walk, spelled at the path a dependent
// writes it. `core::slice::IterMut` was declared first and the `std::slice`
// re-export that answers `std::slice::Iter` did not answer `IterMut`, so a crate
// that names it — clap_builder writes it as a field of its own `flat_map::IterMut`
// — was refused at the path while the type sat in the floor.
//
// A named type is not a walk: the crate does not construct one here, because a
// mutable walk written as a value is still refused (`iter_mut` in a chain) and a
// `for` loop over the sequence is how this build spells the write. What is pinned
// is that both spellings of the name resolve to the one type, and that naming one
// costs the crate nothing.
type SharedWalk<'a, T> = std::slice::Iter<'a, T>;
type ExclusiveWalk<'a, T> = core::slice::IterMut<'a, T>;

struct Both<'a, T> {
    shared: SharedWalk<'a, T>,
    exclusive: ExclusiveWalk<'a, T>,
}

fn described<'a, T>(walk: Option<ExclusiveWalk<'a, T>>) -> &'static str {
    match walk {
        Some(_) => "exclusive",
        None => "none",
    }
}

fn main() {
    let v = [7i32, 8, 9];
    let mut it = v.iter();
    println!("{}", *it.next().unwrap());
    println!("{}", *it.next().unwrap());
    println!("{}", described::<i32>(None));

    let both: Option<Both<'_, i32>> = None;
    println!("{}", if both.is_none() { "empty" } else { "full" });

    let mut w = [1i32, 2, 3];
    for x in w.iter_mut() {
        *x += 10;
    }
    println!("{} {} {}", w[0], w[1], w[2]);
}
