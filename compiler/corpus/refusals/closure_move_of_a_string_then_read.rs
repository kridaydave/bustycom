// A `move` closure over a `Copy` local copies it and the binding stays readable;
// the same closure over a `String` takes it, and the read after is rustc's E0382.
// This is the guard on the `Copy` fix: a capture lowered as a copy for every type
// would make this program compile.
fn main() {
    let s = String::from("hi");
    let _f = move || s.len();
    println!("{}", s);
}
