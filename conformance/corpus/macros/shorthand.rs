// kind = "pass"
// stdout = "5 100\n"
// exit = 0
//
// a struct-literal shorthand whose name the transcriber binds: the field is
// still `n`, and the value it fills is the transcriber's own binding
// ---
struct P { n: i64 }
macro_rules! short {
    () => {{ let n = 5; let p = P { n }; p.n }};
}
fn main() {
    let n = 100;
    println!("{} {}", short!(), n);
}
