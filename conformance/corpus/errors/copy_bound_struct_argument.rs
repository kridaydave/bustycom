// kind = "error"
// code = "E0277"
//
// A turbofish naming a plain struct at a marker-bound parameter: the struct
// derives nothing, so it is not `Copy` and the instantiation is refused where
// the argument is written.
// ---
struct S {
    v: i32,
}

fn f<T: Copy>() {}

fn main() {
    f::<S>();
    println!("ok");
}
