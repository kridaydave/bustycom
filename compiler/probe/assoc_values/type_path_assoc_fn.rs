// The path names a *type* and the item is its associated function: `Vec::as_slice`
// and `String::new` have no `impl` to hold an address in this build, so each is a
// function item the position's signature pins.
fn main() {
    let f: fn(&Vec<i32>) -> &[i32] = Vec::as_slice;
    let v: Vec<i32> = vec![4, 5, 6];
    let s = f(&v);
    let mk: fn() -> String = String::new;
    let text = mk();
    println!("{} {}", s.len(), text.len());
}
