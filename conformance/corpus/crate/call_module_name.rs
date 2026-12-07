// kind = "error"
// code = "E0423"
//
// A module called as a function, with no function of that name: rustc says which it
// found, and a module is not a value.
// ---
mod b {
    pub fn v() -> i32 {
        1
    }
}

fn main() {
    println!("{}", b());
}
