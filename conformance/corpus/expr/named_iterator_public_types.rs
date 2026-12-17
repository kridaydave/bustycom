// kind = "pass"
// stdout = "3\n"
// exit = 0
// ---
// The three walks a crate *names* rather than calls: `core::slice::IterMut` and
// `core::option::IntoIter` have to exist for a signature or a marker `impl` even
// where this build writes the walk as a `for` loop. `syn` writes exactly that
// (`impl<T> TrivialDrop for slice::IterMut<'_, T> {}`).
trait Trivial {}

impl<T> Trivial for core::slice::IterMut<'_, T> {}
impl<T> Trivial for core::option::IntoIter<&T> {}

fn names_a_mutable_walk() -> core::slice::IterMut<'static, u8> {
    loop {}
}

fn main() {
    let _ = names_a_mutable_walk;
    let mut v = vec![1u8, 2];
    let mut total = 0u32;
    for x in &mut v {
        total += *x as u32;
    }
    println!("{}", total);
}
