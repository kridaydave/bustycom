// kind = "error"
// code = "E0308"
//
// A function item coerces to a function pointer only where the signatures agree.
// `takes_str` is `fn(&str) -> i32`, so it is not the `fn(i32) -> i32` the binding
// declares, and rustc answers E0308 for the same program.
// ---
fn takes_str(s: &str) -> i32 {
    s.len() as i32
}

fn main() {
    let call: fn(i32) -> i32 = takes_str;
    println!("{}", call(3));
}
