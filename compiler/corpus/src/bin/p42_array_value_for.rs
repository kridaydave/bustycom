// A `for` over an array by value: rustc's `[T; N]` is an `IntoIterator` that yields
// the elements themselves, so `for x in a` binds a copy of each one where `for x in
// &a` binds `&T`. The elements are `Copy`, so the array is moved as a whole and no
// heap buffer has two owners. The same array read again through `&` prints the same
// numbers, which is what says the walk did not disturb it.
fn main() {
    let a = [1, 2, 3];
    let mut total = 0;
    for x in a {
        total += x;
    }
    println!("{}", total);
    let b = [4u8, 5, 6];
    let mut sum = 0;
    for y in &b {
        sum += *y as u32;
    }
    println!("{}", sum);
}
