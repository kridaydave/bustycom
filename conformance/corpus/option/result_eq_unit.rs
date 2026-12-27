// kind = "pass"
// stdout = "true\nfalse\n"
// exit = 0
// ---
fn main() {
    let a: Result<(), usize> = Ok(());
    let b: Result<(), usize> = Ok(());
    let c: Result<(), usize> = Err(1);
    println!("{}", a == b);
    println!("{}", a == c);
    debug_assert_eq!(a, b);
}
