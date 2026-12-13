// `for x in &mut xs`: rustc walks a `&mut Vec<T>` and binds `&mut T`, and this
// build's loop over a mutable borrow binds copies, so it is refused rather than
// compiled into a program that does not write back.
fn main() {
    let mut xs: Vec<u8> = vec![1, 2];
    let mut total = 0u8;
    for x in &mut xs {
        total += *x;
    }
    println!("{}", total);
}
