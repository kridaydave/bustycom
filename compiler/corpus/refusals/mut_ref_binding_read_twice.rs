// A `&mut` binding is not `Copy`, so reading it as a value moves it: the second
// read is rustc's E0382, and the two words it would hand over are a second live
// `&mut` naming one place.
fn main() {
    let mut n = 1i64;
    let r = &mut n;
    let a = r;
    let b = r;
    println!("{} {}", *a, *b);
}
