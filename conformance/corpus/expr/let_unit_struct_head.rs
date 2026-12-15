// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// A `let` head that names a unit struct *of the scrutinee's own type* covers the one
// value that type has, so rustc accepts it and binds no name. It has to stay accepted:
// the refusal for this shape is only for a name the value cannot be.
// ---
struct U;

fn main() {
    let u = U;
    let U = u;
    println!("ok");
}
