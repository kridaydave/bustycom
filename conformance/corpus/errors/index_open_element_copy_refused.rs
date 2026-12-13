// kind = "refuse"
// stdout = "7\n"
// exit = 0
// code = "BUSTY002"
// phrase = "reading an element whose type is the body's own parameter"
// ---
//
// The same read with the parameter promising `Copy`, which rustc accepts and runs. This
// build has no codegen path for an element read out of a slot whose own type is a binder,
// so the shape is refused by name rather than reported as the `E0308` the case beside it
// used to get — that code says the program is invalid when the program is fine.
//
// The `stdout` and `exit` lines are what rustc does with this program.
fn first<T: Copy>(v: &Vec<T>) -> T {
    v[0]
}

fn main() {
    let v = vec![7u8, 8u8];
    println!("{}", first(&v));
}
