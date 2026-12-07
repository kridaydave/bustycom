// kind = "error"
// code = "E0433"
//
// A call whose path starts with `::`: that names an external crate, so it is not
// this crate's own `shapes`, and rustc refuses to resolve it — here the leading
// colon used to be dropped and the call resolved to the local module.
// ---
mod shapes {
    pub fn area() -> i32 {
        1
    }
}

fn main() {
    println!("{}", ::shapes::area());
}
