// kind = "pass"
// stdout = "true\ntrue\n"
// exit = 0
// ---
fn boom() -> i64 { panic!("kaboom"); }
fn main() {
    println!("{}", std::panic::catch_unwind(boom).is_err());
    println!("{}", std::panic::catch_unwind(|| 42).is_ok());
}
