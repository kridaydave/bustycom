// kind = "error"
// code = "E0107"
//
// A turbofish on a function that declares no type parameters: rustc's `function
// takes 0 generic arguments but 1 generic argument was supplied`. The name is a
// function and nothing about it is unimplemented, so the sentence has to be about
// the argument count rather than about this build.
// ---
fn wide(x: i64) -> i64 {
    x * 2
}

fn main() {
    let g = wide::<i64>;
    println!("{}", g(21));
}
