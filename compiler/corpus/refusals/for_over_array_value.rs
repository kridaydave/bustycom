// `for` over an array by value: the element a loop binding holds is a copy, and
// rustc hands out `T` for a by-value array and `&T` for a borrowed one. Only the
// borrowed forms are implemented, so the by-value one is refused by name.
fn main() {
    let a = [1, 2, 3];
    for x in a {
        println!("{}", x);
    }
}
