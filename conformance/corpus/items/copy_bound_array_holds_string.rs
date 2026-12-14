// kind = "error"
// code = "E0277"
//
// A `Copy` bound asked of an array that holds a buffer: `[String; 2]` is `Copy`
// exactly when its element is, and the element owns a block — rustc's E0277, and the
// first read of a copy here would be a second owner of both allocations.
//
// `#804`'s counterexample read the array twice (E0382); this row asks the bound a
// generic call makes of the same shape, which `Resolution::is_copy` answers from the
// element rather than from the array's head.
// ---
fn pair<T: Copy>(x: T) -> (T, T) {
    (x, x)
}

fn main() {
    let a = [String::from("a"), String::from("b")];
    let p = pair(a);
    let (x, y) = p;
    println!("{} {}", x[0], y[1]);
}
