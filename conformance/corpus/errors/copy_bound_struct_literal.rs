// kind = "error"
// code = "E0277"
//
// A literal is an instantiation like any other: the written argument comes from
// the expected type rather than from the fields, so it has to be judged even
// though nothing else at this site names it.
// ---
struct S<T: Copy> {
    v: T,
}

fn main() {
    let a: S<String> = S { v: String::from("x") };
    println!("{}", a.v.len());
}
