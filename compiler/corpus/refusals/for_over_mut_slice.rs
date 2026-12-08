// `for` over a `&mut [T]`: rustc binds `&mut T`, and a copy of the element would
// silently drop the write back into the slice, so it is refused rather than
// compiled into a program that does not do what it says.
fn main() {
    let mut a = [1, 2, 3];
    for x in &mut a {
        *x = 0;
    }
    println!("{}", a[0]);
}
